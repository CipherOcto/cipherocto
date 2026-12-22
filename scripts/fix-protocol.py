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
    "derivation_output": "the closure carries the locations the stated derivation yielded, so the population can be diffed against the members",
    "non_members": "the closure enumerates every location the derivation yielded or a sweep changed that is not a member, with the reason it is not one",
    "location": "each non-member entry names the location it accounts for",
    "result": "the closure states what the derivation yielded",
    "members": "the closure enumerates the members of the universe",
    "count": "the closure states how many members its enumeration holds, and the number it states is the number of members",
    "layers": "each layer the rule binds names either the mechanism every implementation of that kind goes through, or each implementation",
    "layers_note": "a record whose rule binds no layer says why",
    "layer": "each layer names the kind of implementation the rule binds",
    "binds": "each layer says how the rule reaches that kind",
    "shared_mechanism": "a layer that names a shared mechanism names the one every implementation of that kind goes through",
    "implementations": "a layer that names each implementation names them individually, and each one is a member of the closure",
    "falsification": "each refusal the mechanism adds carries a test that was run, a witness that reaches it, and an outcome",
    "claims": "the record enumerates the substantive claims the changed documents make about the tree and the corpus",
    "claim": "each enumerated claim states what the document asserts",
    "document": "each enumerated claim names the document the claim is about",
    "measurement": "each enumerated claim states how the claim was measured",
    "document_quote": "each enumerated claim quotes the sentence in its own document that makes the claim",
    "disposition": "each class sweep entry states what the batch did about the finding",
    "disposition_note": "a class sweep entry that finds no instance says why",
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
    "evaluated_at": "each predicate symbol names the point at which its condition is evaluated",
    "reads": "each predicate symbol names the input its condition reads",
    "when_absent": "each predicate symbol names the outcome when that input is absent",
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
# What a class sweep finding led to. A sweep that finds an instance and says
# nothing about it is a finding parked: the sixth lens round of the DID batch
# found a registry check that accepts the raw-key payload - named in the
# record's own class sweep - while the document the same batch landed claimed
# the whole tree conforms. The claim and the sweep disagreed and nobody
# reconciled them, so every finding now has to say what the batch did.
DISPOSITIONS = {"superseded", "residual", "out_of_scope", "not_an_instance"}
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
        p.append(f"{where}: the record's kind must be one of {sorted(KINDS)}, got {kind!r}")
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
        _check_claims(rec, where, p)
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
            p.append(f"{sw}: the surface must be a mapping")
            continue
        _text(s, "surface", sw, p)
        # What the surface establishes, as a proposition. A record that names
        # a surface without saying what it is for cannot be checked by anyone
        # but its author, and the author is the party with the defect.
        _text(s, "purpose", sw, p)
        kind = s.get("kind")
        if kind not in SURFACE_KINDS:
            p.append(f"{sw}: the surface's kind must be one of {sorted(SURFACE_KINDS)}, got {kind!r}")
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
            p.append(f"{cw}: the class sweep entry must be a mapping")
            continue
        _text(site, "site", cw, p)
        _text(site, "method", cw, p)
        _text(site, "finding", cw, p)
        _text(site, "class", cw, p)
        # What the batch did about the finding. A sweep that finds an
        # instance and says nothing about it is a finding parked: the DID
        # batch's record named a registry check that accepts the raw-key
        # payload, and the document the same batch landed claimed the whole
        # tree conforms. The claim and the sweep disagreed and nothing
        # reconciled them.
        disposition = site.get("disposition")
        if disposition not in DISPOSITIONS:
            p.append(
                f"{cw}: 'disposition' must be one of {sorted(DISPOSITIONS)}, got {disposition!r}. A "
                "class sweep that finds an instance must say what the batch did about it."
            )
        elif disposition == "not_an_instance":
            _text(site, "disposition_note", cw, p)
        else:
            site_text = str(site.get("site", "")).strip()
            if disposition == "superseded":
                pool = [str(s.get("site", "")) for s in (rec.get("sweep") or []) if isinstance(s, dict)]
                pool += [str(m) for m in ((rec.get("closure") or {}).get("members") or [])]
                what = "the batch's own sweep"
            elif disposition == "residual":
                pool = [str(c.get("rule", "")) for c in (rec.get("conflicts_checked") or []) if isinstance(c, dict)]
                pool += [str(o.get("site", "")) for o in (rec.get("out_of_scope") or []) if isinstance(o, dict)]
                what = "the record's conflicts and out-of-scope notes"
            else:
                pool = [str(o.get("site", "")) for o in (rec.get("out_of_scope") or []) if isinstance(o, dict)]
                what = "the record's out-of-scope notes"
            if site_text and not _covered_by(site_text, pool):
                p.append(
                    f"{cw}: the finding is a {disposition!r} one, but no entry in {what} names "
                    f"{site_text!r}. A finding the record does not reconcile is a finding the "
                    "record parked."
                )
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


def _covered_by(site: str, pool: list[str]) -> bool:
    """True when a site is named by one of the strings in a pool.

    The match runs both ways, because the two sides are written by hand: a
    class sweep names a site as "path §Section" and an out-of-scope note may
    name the same document without the section, and the note that covers the
    whole document covers the section inside it.
    """
    s = site.strip()
    if not s:
        return False
    for candidate in pool:
        c = str(candidate).strip()
        if not c:
            continue
        if c in s or s in c:
            return True
    return False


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
            p.append(f"{cw}: the case must be a mapping")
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
                p.append(f"{sw}: the symbol must be a mapping")
                continue
            _text(sym, "symbol", sw, p)
            kind = sym.get("kind")
            if kind not in SYMBOL_KINDS:
                p.append(f"{sw}: the symbol's kind must be one of {sorted(SYMBOL_KINDS)}, got {kind!r}")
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
            if kind == "predicate":
                # A condition a verifier must evaluate is checkable only when it
                # names the input it reads, the point at which it is evaluated
                # and the outcome when that input is absent. A predicate stated
                # without its input or absent-input outcome is the recurring
                # finding: a window compared against a field no earlier state
                # records, and a height comparison across two domains.
                _text(sym, "evaluated_at", sw, p)
                _text(sym, "reads", sw, p)
                _text(sym, "when_absent", sw, p)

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

    # The count the closure states beside its enumeration. The prose version
    # of this number is the lens's question, because only the lens can re-run
    # the derivation; but the number beside the list is the list's own size,
    # and that is checkable. "Eighteen places" above a list of seventeen
    # members is a count the document itself does not bear out.
    count = _req(closure, "count", f"{where}.closure", p)
    if count is not None:
        if isinstance(count, bool) or not isinstance(count, int):
            p.append(
                f"{where}.closure: 'count' must be an integer, not {type(count).__name__}. It is the "
                "size of the member list, not a phrase about it."
            )
        elif isinstance(members, list) and count != len(members):
            p.append(
                f"{where}.closure: 'count' is {count} but the member list holds {len(members)} "
                "members. A count the document does not bear out is the defect this rule exists "
                "to catch."
            )

    # The locations the stated derivation yielded. The members are the
    # subset of those the claim ranges over, and the output is what the
    # search produced - so the lens can diff the population against the
    # members without re-running the search itself, and a member the output
    # does not hold was not derived by the derivation the record states.
    output = _req(closure, "derivation_output", f"{where}.closure", p)
    if output is not None and not isinstance(output, list):
        p.append(
            f"{where}.closure: 'derivation_output' must be a list of the locations the stated "
            f"derivation yielded, not {type(output).__name__}"
        )
    elif isinstance(output, list):
        for loc in output:
            if not isinstance(loc, str) or not loc.strip():
                p.append(f"{where}.closure: every derived location must be a non-empty string")
        if isinstance(members, list):
            for member in members:
                if not isinstance(member, str) or not member.strip():
                    continue
                if not any(member == loc for loc in output if isinstance(loc, str)):
                    p.append(
                        f"{where}.closure: member {member!r} is not among the locations the stated "
                        "derivation yielded, so the enumeration was not derived by it"
                    )

    # The derivation states the SEARCH, not the result. A derivation that
    # already writes the members down is not a search a reader can run again:
    # it is the answer with the question attached. The token of a member is
    # the text after its location, and the derivation must not contain it.
    derivation = closure.get("derivation")
    if isinstance(derivation, str) and isinstance(members, list):
        for member in members:
            if not isinstance(member, str) or not member.strip():
                continue
            # The needle is the member's name after its location: the whole
            # name would be missed by a derivation that names the thing in
            # prose, and the last word alone would be named by any sentence
            # that uses that word.
            pieces = member.split(None, 1)
            token = pieces[1] if len(pieces) > 1 else member
            for start in _occurrences(derivation, token):
                # A token that is the prefix of a longer name is not the
                # member: "§C7.1" is a prefix of "§C7.1.2", and a derivation
                # that names the second has not written the first down.
                tail = derivation[start + len(token) : start + len(token) + 1]
                if tail and (tail.isalnum() or tail in "._-§"):
                    continue
                p.append(
                    f"{where}.closure: the derivation names {token!r}, which is a member of the "
                    "enumeration. A derivation states the search that produced the members, not the "
                    "members: a reader cannot re-run a list that is already written down."
                )
                break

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
                p.append(f"{lw}: the layer must be a mapping")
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

    # The reverse direction: what the derivation yielded and what the sweep
    # changed, but the claim does not range over. The member check runs from
    # the members to the output and the sweep; a derivation that yielded a
    # place that is not a member, or a sweep that changed a site the closure
    # does not hold, is an enumeration shorter than its own search. Every such
    # place is listed in `non_members` with the reason it is not a member.
    #
    # The field is required and may be an empty list: `_req` refuses an empty
    # list, so its presence is checked here by hand and released from that
    # check.
    non_members = None
    if "non_members" not in closure:
        p.append(f"{where}.closure: missing required key 'non_members'")
    else:
        non_members = closure.get("non_members")
        if not isinstance(non_members, list):
            p.append(
                f"{where}.closure: 'non_members' must be a list of the locations the derivation "
                f"yielded or the sweep changed that are not members, not "
                f"{type(non_members).__name__}"
            )
            non_members = None

    sweep = rec.get("sweep")
    member_set = (
        {m.strip() for m in members if isinstance(m, str) and m.strip()}
        if isinstance(members, list)
        else set()
    )
    changed_sites = [
        str(s.get("site", "")).strip()
        for s in (sweep if isinstance(sweep, list) else [])
        if isinstance(s, dict) and str(s.get("status", "")).strip() == "changed"
    ]
    non_member_locations: set[str] = set()
    if isinstance(non_members, list):
        for i, entry in enumerate(non_members):
            nw = f"{where}.closure.non_members[{i}]"
            if not isinstance(entry, dict):
                p.append(f"{nw}: the non-member entry must be a mapping")
                continue
            _text(entry, "location", nw, p)
            _text(entry, "reason", nw, p)
            loc = str(entry.get("location", "")).strip()
            if not loc:
                continue
            non_member_locations.add(loc)
            if loc in member_set:
                p.append(
                    f"{nw}: location {loc!r} is also a member of the closure, so it cannot be a "
                    "non-member"
                )
            yielded = isinstance(output, list) and any(
                isinstance(x, str) and x.strip() == loc for x in output
            )
            # A non-member location accounts for a changed swept site when the
            # two strings name the same place up to a separator. Plain
            # substring matching would let a bare directory prefix ("rfcs")
            # account for every changed site under it.
            swept = any(_same_place(loc, site) for site in changed_sites)
            if not swept and not yielded:
                p.append(
                    f"{nw}: location {loc!r} is neither a location the stated derivation yielded "
                    "nor a changed swept site, so the non-member entry accounts for nothing"
                )

    if isinstance(output, list):
        for loc in output:
            if not isinstance(loc, str) or not loc.strip():
                continue
            if loc.strip() in member_set:
                continue
            if loc.strip() not in non_member_locations:
                p.append(
                    f"{where}.closure: derived location {loc!r} is not a member and is not listed "
                    "in 'non_members', so the enumeration omits a site the derivation yielded"
                )

    # Every member is named by a swept site.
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

    # A changed swept site that contains no member of the closure is a site the
    # sweep changed outside the population the closure enumerates, unless the
    # record accounts for it as a non-member.
    if isinstance(sweep, list) and isinstance(members, list):
        for site in sweep:
            if not isinstance(site, dict):
                continue
            if str(site.get("status", "")).strip() != "changed":
                continue
            raw_site = site.get("site", "")
            if not isinstance(raw_site, str) or not raw_site.strip():
                continue
            if any(member in raw_site for member in member_set):
                continue
            if any(_same_place(loc, raw_site) for loc in non_member_locations):
                continue
            p.append(
                f"{where}.closure: swept site {raw_site.strip()!r} changed and contains no member "
                "of the closure, and is not listed in 'non_members'"
            )


def _same_place(a: str, b: str) -> bool:
    """True when two strings name the same place up to a boundary.

    A non-member location accounts for a changed swept site when the two name
    the same place: equal, or one is the other followed by a separator (a
    qualifier, a list, a clause) and not a path continuation. So
    `rfcs/draft/x.md §Q` accounts for `rfcs/draft/x.md §Q, the table`, while
    `rfcs` does not account for `rfcs/draft/x.md §Q` because the character
    after the prefix is `/`.
    """
    a, b = a.strip(), b.strip()
    if not a or not b:
        return False
    if a == b:
        return True
    for short, long in ((a, b), (b, a)):
        if long.startswith(short) and long[len(short) : len(short) + 1] in {
            " ",
            ",",
            ";",
            ":",
            "—",
            "–",
        }:
            return True
    return False


def _occurrences(haystack: str, needle: str) -> list[int]:
    """Every index at which the needle appears in the haystack."""
    if not needle:
        return []
    found: list[int] = []
    start = haystack.find(needle)
    while start != -1:
        found.append(start)
        start = haystack.find(needle, start + 1)
    return found


def _check_claims(rec: dict, where: str, p: list[str]) -> None:
    """The substantive claims the changed documents make, each with its source.

    A record backs a MECHANISM: it says what the change must establish. The
    documents the change lands in also make claims - about the tree, about the
    corpus, about how long a string is - and those claims were unbacked until
    the second lens of the DID batch found three of them false: a payload's
    length range, a whole-tree conformance claim, and a statement that no
    implementation emitted a form the tree emits. The record could not see
    them, because it was not looking at the documents: it was looking at the
    mechanism.

    So the record now enumerates the claims the documents make, and each one
    names the source it rests on and how it was measured. Whether a claim says
    MORE than its source says is still the lens's question - a restatement
    inherits its source's scope, and the validator cannot judge scope - but a
    claim now has somewhere to sit, and a claim that is not enumerated is a
    claim nobody checked.
    """
    claims = _req(rec, "claims", where, p)
    if claims is None:
        return
    if not isinstance(claims, list):
        p.append(
            f"{where}: 'claims' must be a list of the claims the changed documents make, not "
            f"{type(claims).__name__}. The documents this change lands in make claims about the "
            "tree and the corpus, and a claim that is not enumerated is a claim nobody checked."
        )
        return

    documents = rec.get("documents")
    known = {str(d).strip() for d in documents if isinstance(documents, list)} if isinstance(documents, list) else set()
    for i, entry in enumerate(claims):
        ew = f"{where} claims[{i}]"
        if not isinstance(entry, dict):
            p.append(f"{ew}: the claim must be a mapping")
            continue
        _text(entry, "claim", ew, p)
        _text(entry, "document", ew, p)
        _text(entry, "authority", ew, p)
        _text(entry, "authority_quote", ew, p)
        _text(entry, "measurement", ew, p)
        # The sentence in the claim's OWN document that makes the claim. The
        # source the claim rests on is the external document the authority
        # names; without the document's own sentence, a claim can be filed
        # against a document that does not make it - which is how the second
        # lens of the protocol change found a claim about the tree filed
        # against the RFC that corrected it.
        _text(entry, "document_quote", ew, p)
        document = str(entry.get("document", "")).strip()
        if document and known and document not in known:
            p.append(
                f"{ew}: 'document' is {document!r}, which is not one of the record's own documents "
                f"({sorted(known)}). A claim about a document this record does not touch belongs to "
                "that document's own record."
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
            p.append(f"{ew}: the falsification must be a mapping")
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
            p.append(f"{sw}: the swept site must be a mapping")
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
            p.append(f"{cw}: the conflict must be a mapping")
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
            p.append(f"{ow}: the out-of-scope note must be a mapping")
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


def _duplicate_yaml_keys(raw: str) -> list[str]:
    """The keys a YAML mapping states twice.

    A duplicate key is invisible to a plain parse: the reader keeps the
    last value and the earlier one is gone, so a record can carry two
    counts and the check reads one of them. The record's own text holds
    the evidence, so the text is read for it.
    """
    try:
        import yaml  # type: ignore
    except ImportError:
        return []

    duplicates: list[str] = []

    class _NoDuplicates(yaml.SafeLoader):
        pass

    def _mapping(loader, node, deep=False):
        mapping = {}
        for key_node, value_node in node.value:
            key = loader.construct_object(key_node, deep=deep)
            if key in mapping:
                duplicates.append(f"{key!r} at line {key_node.start_mark.line + 1}")
            mapping[key] = loader.construct_object(value_node, deep=deep)
        return mapping

    _NoDuplicates.add_constructor(yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG, _mapping)
    try:
        yaml.load(raw, _NoDuplicates)
    except Exception:
        return duplicates
    return duplicates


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
    duplicates = _duplicate_yaml_keys(raw)
    if duplicates:
        raise Unverifiable(
            f"{path}: the record states a key twice ({'; '.join(duplicates)}), so its earlier value "
            "is invisible to the check and the record cannot be read unambiguously"
        )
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


def _document_quote_verdict(entry: dict, root: Path) -> tuple[str, str]:
    """The sentence in a claim's own document that makes the claim.

    The authority of a claim names where the claim rests; the document of a
    claim names the document the claim is about. The sentence that makes the
    claim inside that document is what the two can be checked against, and
    without it a claim can be filed against a document that never says it.
    """
    document = str(entry.get("document", "")).strip()
    quote = str(entry.get("document_quote", "")).strip()
    if not document or not quote:
        return "skip", "the claim names no document or no document quote"
    # A quote of one or two words matches almost any document: "the" is in
    # every file. The authority quote carries the same rule and the same
    # limits, and a rule that checks one of them and not the other checks
    # the weaker half of the pair.
    if len(quote.split()) < MIN_QUOTE_WORDS or len(quote) < MIN_QUOTE_CHARS:
        return (
            "unreadable",
            f"the document quote is {len(quote.split())} word(s) and {len(quote)} character(s); "
            f"a quote must be at least {MIN_QUOTE_WORDS} words and {MIN_QUOTE_CHARS} characters",
        )
    target = root / document
    if not target.is_file():
        return "unreadable", f"the document {document} does not exist"
    text = target.read_text(encoding="utf-8", errors="replace")
    if _quote_present(quote, text):
        return "ok", ""
    return "absent", f"the quote is not in {document}"


def _verify_claim_quotes(rec: dict, path_name: str, state: str, root: Path):
    """Read every claim's source and every claim's own document back.

    The claim's source is the external document the claim rests on. The
    claim's own document is the document the claim is about, and it has to
    carry the sentence that makes the claim: a claim filed against a
    document that does not say it is a claim nobody wrote. Both verdicts are
    returned so that a pending record's failure is a failure and a landed
    record's is a drift.

    This is a function and not a block inside the verifier so that the
    self-test can exercise it: a rule that only ever runs inside the
    verifier's loop has no witness, and a witness is the only way to know
    that deleting the loop would be noticed.
    """
    verified = 0
    absent: list[str] = []
    unreadable: list[str] = []
    drifted: list[str] = []
    for i, entry in enumerate(rec.get("claims") or []):
        if not isinstance(entry, dict):
            continue
        where = f"{path_name} claims[{i}]"
        verdict, detail = _quote_verdict(entry, root)
        if verdict == "ok":
            verified += 1
        elif verdict == "unreadable":
            (unreadable if state == "pending" else drifted).append(f"{where}: {detail}")
        elif verdict != "skip":
            # A claim that names no source is skipped here and not skipped
            # below: the document quote is a different sentence and is
            # checked on its own.
            line = f"{where}: {detail}"
            (absent if state == "pending" else drifted).append(line)
        verdict, detail = _document_quote_verdict(entry, root)
        if verdict == "ok":
            verified += 1
        elif verdict == "unreadable":
            (unreadable if state == "pending" else drifted).append(f"{where}: {detail}")
        elif verdict != "skip":
            line = f"{where}: {detail}"
            (absent if state == "pending" else drifted).append(line)
    return verified, absent, unreadable, drifted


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

        ok, absent_lines, unread_lines, drift_lines = _verify_claim_quotes(rec, path.name, state, REPO)
        verified += ok
        absent.extend(absent_lines)
        unreadable.extend(unread_lines)
        drifted.extend(drift_lines)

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
                        "evaluated_at": "when the link is verified",
                        "reads": "the presented predecessor set",
                        "when_absent": "the link is refused as unsatisfied",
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
            "count": 1,
            "derivation_output": ["rfcs/draft/x.md §A"],
            "non_members": [],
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
        # The claims the changed documents make about the tree and the corpus.
        # A record backs a mechanism; the documents it lands in also assert
        # things, and those assertions were unbacked until the DID batch's
        # second lens found three of them false.
        "claims": [
            {
                "claim": "the canonical DID of a key is the hash form",
                "document": "rfcs/draft/x.md",
                "authority": "rfcs/draft/x.md §A",
                "authority_quote": "the canonical DID is minted as the hash of the key",
                "document_quote": "the canonical DID is minted as the hash of the key",
                "measurement": "ran the tree's own mint on a fixed key and read the payload",
            }
        ],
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
                "disposition": "not_an_instance",
                "disposition_note": "the section states no noun phrase at all",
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
        ("an unknown record kind", lambda r: r.__setitem__("kind", "prose"), "the record's kind must be one of"),
        ("a symbol kind outside the enum", lambda r: r["cases"][0]["symbols"][0].__setitem__("kind", "vibes"), "the symbol's kind must be one of"),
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
        ("a case is not a mapping", lambda r: r["cases"].__setitem__(0, "first"), "the case must be a mapping"),
        ("a symbol is not a mapping", lambda r: r["cases"][0]["symbols"].__setitem__(0, "x"), "the symbol must be a mapping"),
    ],
    "evaluated_at": [
        (
            "a predicate symbol with no evaluation point",
            lambda r: r["cases"][1]["symbols"][1].pop("evaluated_at"),
            "missing required key 'evaluated_at'",
        ),
    ],
    "reads": [
        (
            "a predicate symbol naming no input it reads",
            lambda r: r["cases"][1]["symbols"][1].pop("reads"),
            "missing required key 'reads'",
        ),
    ],
    "when_absent": [
        (
            "a predicate symbol naming no absent-input outcome",
            lambda r: r["cases"][1]["symbols"][1].pop("when_absent"),
            "missing required key 'when_absent'",
        ),
    ],
    "symbols": [
        ("a case carries no symbol and does not say why", lambda r: r["cases"][0].__setitem__("symbols", []), "'symbols' must be a non-empty list"),
    ],
    "surface_added": [
        ("no surface named at all", lambda r: r.__setitem__("surface_added", []), "'surface_added' must be a non-empty list"),
        (
            "a surface whose kind is outside the enum",
            lambda r: r["surface_added"][0].__setitem__("kind", "vibes"),
            "the surface's kind must be one of",
        ),
        ("a surface is not a mapping", lambda r: r["surface_added"].__setitem__(0, "a MUST"), "the surface must be a mapping"),
        ("no surface named", lambda r: r.__setitem__("surface_added", []), "'surface_added' must be a non-empty list"),
    ],
    "sweep": [
        ("no swept site at all", lambda r: r.__setitem__("sweep", []), "'sweep' must be a non-empty list"),
        ("a swept site is not a mapping", lambda r: r["sweep"].__setitem__(0, "a site"), "the swept site must be a mapping"),
        ("no sweep at all", lambda r: r.__setitem__("sweep", []), "'sweep' must be a non-empty list"),
    ],
    "conflicts_checked": [
        ("no conflict examined", lambda r: r.__setitem__("conflicts_checked", []), "'conflicts_checked' must be a non-empty list"),
        (
            "a conflict the record says is incompatible with the new rule",
            lambda r: r["conflicts_checked"][0].__setitem__("verdict", "incompatible"),
            "is INCOMPATIBLE with the new rule",
        ),
        ("a conflict is not a mapping", lambda r: r["conflicts_checked"].__setitem__(0, "a rule"), "the conflict must be a mapping"),
        ("a conflict left unexamined", lambda r: r.__setitem__("conflicts_checked", []), "'conflicts_checked' must be a non-empty list"),
    ],
    "count": [
        (
            "a closure that states no count at all",
            lambda r: r["closure"].pop("count"),
            "missing required key 'count'",
        ),
        (
            "a closure count that is not a number",
            lambda r: r["closure"].__setitem__("count", "one implementation"),
            "'count' must be an integer",
        ),
        (
            "a closure count that does not match the member list",
            lambda r: r["closure"].__setitem__("count", 9),
            "but the member list holds 1 members",
        ),
    ],
    "claims": [
        ("no claims enumerated", lambda r: r.__setitem__("claims", []), "'claims' is empty"),
        (
            "claims that are not a list",
            lambda r: r.__setitem__("claims", "a claim"),
            "'claims' must be a list of the claims the changed documents make",
        ),
        ("a claim that is not a mapping", lambda r: r["claims"].__setitem__(0, "a claim"), "the claim must be a mapping"),
        (
            "a claim about a document the record does not touch",
            lambda r: r["claims"][0].__setitem__("document", "rfcs/draft/other.md"),
            "which is not one of the record's own documents",
        ),
        (
            "a claim that names no source",
            lambda r: (
                r["claims"][0].pop("authority"),
                r["claims"][0].pop("authority_quote"),
            ),
            "missing required key 'authority'",
        ),
        (
            "a claim whose source names no sentence",
            lambda r: r["claims"][0].pop("authority_quote"),
            "missing required key 'authority_quote'",
        ),
    ],
    "document": [
        (
            "a claim that names no document",
            lambda r: r["claims"][0].__setitem__("document", " "),
            "'document' is whitespace only",
        ),
    ],
    "document_quote": [
        (
            "a claim that names no sentence in its own document",
            lambda r: r["claims"][0].pop("document_quote"),
            "missing required key 'document_quote'",
        ),
    ],
    "derivation_output": [
        (
            "a derivation that yielded nothing",
            lambda r: r["closure"].__setitem__("derivation_output", []),
            "'derivation_output' is empty",
        ),
        (
            "a derivation output that is not a list",
            lambda r: r["closure"].__setitem__("derivation_output", "a place"),
            "'derivation_output' must be a list",
        ),
        (
            "a member the stated derivation did not yield",
            lambda r: r["closure"].__setitem__("derivation_output", ["rfcs/draft/x.md §B"]),
            "is not among the locations the stated derivation yielded",
        ),
        (
            "a derivation output that holds an empty location",
            lambda r: r["closure"]["derivation_output"].append(" "),
            "every derived location must be a non-empty string",
        ),
        (
            "a derivation that writes the members down instead of the search",
            lambda r: r["closure"].__setitem__(
                "derivation", "searched the tree and found rfcs/draft/x.md §A"
            ),
            "the derivation names",
        ),
    ],
    "out_of_scope_site": [
        (
            "an out of scope note that names no site",
            lambda r: r["out_of_scope"][0].pop("site"),
            "missing required key 'site'",
        ),
    ],
    "claim": [
        (
            "a claim that states nothing",
            lambda r: r["claims"][0].__setitem__("claim", " "),
            "'claim' is whitespace only",
        ),
    ],
    "measurement": [
        (
            "a claim with no measurement",
            lambda r: r["claims"][0].__setitem__("measurement", ""),
            "'measurement' is empty",
        ),
    ],
    "disposition": [
        (
            "a finding with no disposition",
            lambda r: r["class_sweep"][0].pop("disposition"),
            "'disposition' must be one of",
        ),
        (
            "a disposition outside the set",
            lambda r: r["class_sweep"][0].__setitem__("disposition", "parked"),
            "'disposition' must be one of",
        ),
        (
            "a superseded finding the batch never swept",
            lambda r: (
                r["class_sweep"][0].__setitem__("disposition", "superseded"),
                r["class_sweep"][0].__setitem__("site", "rfcs/draft/y.md §Z"),
            ),
            "the finding is a 'superseded' one",
        ),
        (
            "a residual finding the record never reconciled",
            lambda r: (
                r["class_sweep"][0].__setitem__("disposition", "residual"),
                r["class_sweep"][0].__setitem__("site", "rfcs/draft/y.md §Z"),
            ),
            "the finding is a 'residual' one",
        ),
        (
            "an out-of-scope finding the record never listed",
            lambda r: (
                r["class_sweep"][0].__setitem__("disposition", "out_of_scope"),
                r["class_sweep"][0].__setitem__("site", "rfcs/draft/y.md §Z"),
            ),
            "the finding is a 'out_of_scope' one",
        ),
    ],
    "disposition_note": [
        (
            "a not-an-instance finding with no note",
            lambda r: r["class_sweep"][0].pop("disposition_note"),
            "missing required key 'disposition_note'",
        ),
    ],
    "class_sweep": [
        ("no class swept and no reason given", lambda r: r.__setitem__("class_sweep", []), "'class_sweep' must be a non-empty list"),
        ("a class sweep entry is not a mapping", lambda r: r["class_sweep"].__setitem__(0, "a site"), "the class sweep entry must be a mapping"),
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
        ("an out-of-scope note is not a mapping", lambda r: r["out_of_scope"].__setitem__(0, "a place"), "the out-of-scope note must be a mapping"),
        ( "the record declines to edit a place it edited", lambda r: r["out_of_scope"].append({"site": "rfcs/draft/x.md §A", "reason": "not this round"}), "cannot both decline to edit a place and edit it", ),
    ],
    "reason": [
        ("an out-of-scope note says no reason", lambda r: r["out_of_scope"][0].pop("reason"), "missing required key 'reason'"),
        (
            "a non-member entry says no reason",
            lambda r: (
                r["closure"]["derivation_output"].append("rfcs/draft/x.md §Q"),
                r["closure"]["non_members"].append({"location": "rfcs/draft/x.md §Q"}),
            ),
            "missing required key 'reason'",
        ),
    ],
    "non_members": [
        (
            "a closure that accounts for no non-member",
            lambda r: r["closure"].pop("non_members"),
            "missing required key 'non_members'",
        ),
        (
            "a non_members value that is not a list",
            lambda r: r["closure"].__setitem__("non_members", "a place"),
            "'non_members' must be a list",
        ),
        (
            "a non-member entry that is not a mapping",
            lambda r: r["closure"]["non_members"].append("a place"),
            "the non-member entry must be a mapping",
        ),
        (
            "a derived location that is not a member and is not accounted for",
            lambda r: r["closure"]["derivation_output"].append("rfcs/draft/x.md §Q"),
            "derived location",
        ),
        (
            "a changed swept site that contains no member and is not accounted for",
            lambda r: r["sweep"].append(
                {
                    "site": "rfcs/draft/x.md §Q",
                    "object": "X.y",
                    "asserts": "q is H(D || x)",
                    "rule_subject": "the rule that q is H(D || x)",
                    "qualifiers_present": "yes",
                    "method": "read §Q in full",
                    "status": "changed",
                    "note": "",
                }
            ),
            "contains no member of the closure",
        ),
    ],
    "location": [
        (
            "a non-member entry that names no location",
            lambda r: r["closure"]["non_members"].append({"reason": "outside the claimed set"}),
            "missing required key 'location'",
        ),
        (
            "a non-member location that is also a member",
            lambda r: r["closure"]["non_members"].append(
                {"location": "rfcs/draft/x.md §A", "reason": "outside the claimed set"}
            ),
            "is also a member of the closure",
        ),
        (
            "a non-member location the derivation did not yield and no sweep changed",
            lambda r: r["closure"]["non_members"].append(
                {"location": "rfcs/draft/nowhere.md §Q", "reason": "outside the claimed set"}
            ),
            "neither a location the stated derivation yielded nor a changed swept site",
        ),
        (
            "a non-member location that merely prefixes a changed swept site",
            lambda r: r["closure"]["non_members"].append(
                {"location": "rfcs", "reason": "outside the claimed set"}
            ),
            "accounts for nothing",
        ),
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
        (
            "a must surface that names no party_holds at all",
            lambda r: r["surface_added"][0].pop("party_holds"),
            "missing required key 'party_holds'",
        ),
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
        ("a layer that is not a mapping", lambda r: r["closure"]["layers"].__setitem__(0, "the serializers"), "the layer must be a mapping"),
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
        ("a falsification that is not a mapping", lambda r: r["falsification"].__setitem__(0, "deleted the check"), "the falsification must be a mapping"),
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
        lambda r: r["cases"][0]["symbols"][0].update(
            {
                "kind": "predicate",
                "evaluated_at": "when x is read",
                "reads": "x",
                "when_absent": "the record is refused",
            }
        ),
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
            r["closure"]["non_members"].append(
                {
                    "location": "rfcs/draft/x.md §Y",
                    "reason": "this site asserts z, which the closure does not claim over",
                }
            ),
        ),
    ),
    (
        "a derivation output that is not a member, accounted for",
        lambda r: (
            r["closure"]["derivation_output"].append("rfcs/draft/x.md §Q"),
            r["closure"]["non_members"].append(
                {
                    "location": "rfcs/draft/x.md §Q",
                    "reason": "reachable by the search but outside the claimed set",
                }
            ),
        ),
    ),
    (
        "a non-member location that accounts for a changed swept site up to a boundary",
        lambda r: (
            r["sweep"].append(
                {
                    "site": "rfcs/draft/x.md §Y, the qualifier",
                    "object": "X.y",
                    "asserts": "y is H(D || x)",
                    "rule_subject": "the rule that y is H(D || x)",
                    "qualifiers_present": "yes",
                    "method": "read §Y in full",
                    "status": "changed",
                    "note": "",
                }
            ),
            r["closure"]["non_members"].append(
                {
                    "location": "rfcs/draft/x.md §Y",
                    "reason": "outside the claimed set",
                }
            ),
        ),
    ),
    (
        "a layer that names each implementation instead of a shared mechanism",
        lambda r: (
            r["closure"]["members"].append("rfcs/draft/x.md §Y"),
            r["closure"].__setitem__("count", 2),
            # The derivation yields the member it enumerates.
            r["closure"]["derivation_output"].append("rfcs/draft/x.md §Y"),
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
        "a second claim, naming a second document",
        lambda r: (
            r["documents"].append("rfcs/draft/y.md"),
            r["claims"].append(
                {
                    "claim": "the second document states the same rule",
                    "document": "rfcs/draft/y.md",
                    "authority": "rfcs/draft/y.md §A",
                    "authority_quote": "the second document states the same rule",
                    "document_quote": "the second document states the same rule",
                    "measurement": "read the section and compared it with the first",
                }
            ),
        ),
    ),
    (
        "a finding the batch superseded, swept in the batch's own sweep",
        lambda r: (
            r["class_sweep"][0].__setitem__("disposition", "superseded"),
            r["class_sweep"][0].__setitem__("site", "rfcs/draft/x.md §A"),
            r["class_sweep"][0].pop("disposition_note"),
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
        lambda r: (
            r["closure"]["members"].append("§A"),
            # The count follows the list it counts: the limit is about the
            # coverage rule, and a limit that only holds because a second rule
            # fires first is not a limit of the rule it names.
            r["closure"].__setitem__("count", 2),
            # The derivation the members came from yields the member too:
            # the limit is about the coverage rule, not about the derivation.
            r["closure"]["derivation_output"].append("§A"),
        ),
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
    (
        "a claim's breadth is not judged - the rule checks that a claim names a source and a "
        "measurement, and not that the claim says no more than its source says, so a restatement "
        "wider than the document it cites passes the gate",
        lambda r: r["claims"][0].__setitem__(
            "claim", "every key in the tree has a DID of exactly 42 characters"
        ),
    ),
    (
        "the alias rule compares the static text of the rules' messages - two rules whose "
        "messages differ only in a dynamic part share that text and are refused together, so "
        "the refusal cannot say which of them was the one no fixture reached",
        lambda r: r["surface_added"][0].__setitem__("party_holds", "the mapping it resolves"),
    ),
    (
        "the derivation rule sees the name of a member after its location, and requires a "
        "boundary after it - so a derivation that names a member in other words is not caught",
        lambda r: r["closure"].__setitem__(
            "derivation", "searched the tree for the places that hold a DID and read each one"
        ),
    ),
    (
        "a claim's document quote is verified when the quotes are verified and not when the record "
        "is checked - the record check reads no file, so a claim whose document does not carry its "
        "sentence passes the record check and is caught by the quote verifier. The quote must "
        "be a sentence of at least four words and twenty characters, and it is checked for "
        "presence and not for making the claim",
        lambda r: r["claims"][0].__setitem__(
            "document_quote", "a sentence that is not in the document the claim is about"
        ),
    ),
    (
        "a disposition's adequacy is not judged - a finding is reconciled by being named in an "
        "out-of-scope note or a conflict, and the rule does not read what that note says, so a "
        "reconciliation that says nothing passes the gate",
        lambda r: (
            r["class_sweep"][0].__setitem__("disposition", "residual"),
            r["class_sweep"][0].__setitem__("site", "rfcs/draft/x.md §Z"),
        ),
    ),
    (
        "a member that no layer binds is not caught - the layer rule runs from the layers to the "
        "members and not from the members to the layers, so a member outside every layer passes "
        "the gate",
        lambda r: _add_unlayered_member(r),
    ),
    (
        "a non-member location accounts for a changed swept site when the two strings name the "
        "same place up to a separator - the check does not judge that the location is really the "
        "site, so a neighbouring place sharing the prefix passes",
        lambda r: (
            r["sweep"].append(
                {
                    "site": "rfcs/draft/x.md §Y, the qualifier",
                    "object": "X.y",
                    "asserts": "y is H(D || x)",
                    "rule_subject": "the rule that y is H(D || x)",
                    "qualifiers_present": "yes",
                    "method": "read §Y in full",
                    "status": "changed",
                    "note": "",
                }
            ),
            r["closure"]["non_members"].append(
                {"location": "rfcs/draft/x.md §Y", "reason": "outside the claimed set"}
            ),
        ),
    ),
    (
        "a dependent document's narration of the edited document is not read - the validator "
        "cannot see that an edit makes an Accepted RFC's or a mission's present-tense sentence "
        "false, so a record that swept only the edited document passes",
        lambda r: r.__setitem__("sweep_method", "read only the edited document and ran the gates"),
    ),
    (
        "an out-of-scope site need not appear in class_sweep - a Drift finding recorded only in "
        "out_of_scope omits the class of the finding and the record still passes",
        lambda r: r["out_of_scope"].append(
            {"site": "rfcs/draft/z.md §Z", "reason": "Drift recorded in a document this round does not edit"}
        ),
    ),
    (
        "a correction is not swept into later prose that reasons from it - the validator reads the "
        "record and not the document's later sections, so a claim corrected in its own section can "
        "survive in Rationale, Error Handling or a table that cites it",
        lambda r: r["claims"][0].__setitem__("measurement", "read the corrected section only"),
    ),
    (
        "a struct's declared fields are not diffed against its DCS field-id table - the validator "
        "does not parse the RFC code blocks, so a field added to a struct by an earlier revision and "
        "omitted from the table passes unless the record names it",
        lambda r: r["acceptance_test"] and r.__setitem__(
            "acceptance_test", "checked the DCS field-id table against the struct declaration"
        ),
    ),
    (
        "a record's prose claim about the tooling is not checked against the tooling - the "
        "validator reads symbols, quotes and structure, so a stale count or a false statement in "
        "acceptance passes the gate",
        lambda r: r.__setitem__(
            "acceptance", "the self-test passes all 99 documented limits and every gate is green"
        ),
    ),
    (
        "a symbol's stated value is not checked against the table it cites - the validator checks "
        "that the quoted sentence is present, not that a number or width in resolution agrees with "
        "the cited source, so a wrong byte length passes the gate",
        lambda r: r["cases"][0]["symbols"][0].__setitem__(
            "resolution", "field 3 is a 0-byte constant with no entries"
        ),
    ),
    (
        "a listed document need not be swept - no rule requires a document named in 'documents' "
        "to have a sweep site, so a record that names a sibling document a rule moved to and never "
        "records what it asserts passes the gate",
        lambda r: r["documents"].append("rfcs/draft/networking/0982-broadcast-admission-for-the-routers-served-kinds.md"),
    ),
]


def _add_unlayered_member(rec: dict) -> None:
    """Add a closure member that no layer binds.

    The limit is that the layer rule runs from the layers to the members, so a
    member outside every layer is not reported. The member is added with
    everything the other rules need - the count follows the list it counts, the
    stated derivation yielded it, and a swept site names it - so the record
    passes for the one reason the limit names and for no other.
    """
    member = "rfcs/draft/y.md §B"
    closure = rec["closure"]
    closure["members"].append(member)
    closure["count"] = len(closure["members"])
    closure["derivation_output"].append(member)
    site = dict(rec["sweep"][0])
    site["site"] = member
    rec["sweep"].append(site)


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


def _rule_segments(expr) -> tuple[tuple[str, bool], ...]:
    """The template of a message: its literal text and its placeholders.

    A rule's identity has to survive the record's own values, so the
    template keeps the literal parts and marks the parts that carry the
    record's values as placeholders. The template is what tells one
    rule's message from another's when the two share their first words.
    """
    import ast as _ast

    if isinstance(expr, _ast.JoinedStr):
        out: list[tuple[str, bool]] = []
        for value in expr.values:
            if isinstance(value, _ast.Constant) and isinstance(value.value, str):
                out.append((value.value, False))
            else:
                out.append(("\x00", True))
        return tuple(out)
    if isinstance(expr, _ast.Constant) and isinstance(expr.value, str):
        return ((expr.value, False),)
    if isinstance(expr, _ast.BinOp) and isinstance(expr.op, _ast.Add):
        return _rule_segments(expr.left) + _rule_segments(expr.right)
    return (("\x00", True),)


def _rule_specs() -> list[dict]:
    """Every rule the validator can report, with the template of its message.

    A rule is identified by its own template, not by its first words: two
    rules that begin alike are two rules, and a fixture asserts one of
    them by naming the text that is theirs.
    """
    import ast as _ast

    tree = _ast.parse(Path(__file__).read_text())
    specs: list[dict] = []
    seen: set[tuple[str, str]] = set()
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
            segments = _rule_segments(sub.args[0])
            literal = "".join(text for text, dynamic in segments if not dynamic)
            key = (node.name, literal)
            if key in seen:
                continue
            seen.add(key)
            specs.append(
                {
                    "function": node.name,
                    "segments": segments,
                    "literal": literal,
                    "chunks": _static_chunks(sub.args[0]),
                }
            )
    return specs


def _spec_pattern(spec: dict):
    """The pattern that recognizes a rule's own message."""
    import re

    parts = []
    for text, dynamic in spec["segments"]:
        parts.append(".*?" if dynamic else re.escape(text))
    return re.compile("".join(parts), re.S)


def _compiled_specs(specs=None):
    """The rules and the patterns that recognize their messages."""
    specs = _rule_specs() if specs is None else specs
    return [(index, spec, _spec_pattern(spec)) for index, spec in enumerate(specs)]


def _message_owner(message: str, compiled) -> int | None:
    """Which rule produced this message.

    The most specific template that matches owns the message. When two
    templates match equally well the message belongs to neither: an
    ambiguous owner is reported rather than guessed, because a guess
    here is what lets a rule nobody tests pass for a rule that is.
    """
    best = None
    owners: list[int] = []
    for index, spec, pattern in compiled:
        if not pattern.search(message):
            continue
        weight = len(spec["literal"])
        if best is None or weight > best:
            best = weight
            owners = [index]
        elif weight == best:
            owners.append(index)
    if len(owners) != 1:
        return None
    return owners[0]


def _expects_present(problems, expect: str) -> bool:
    """Whether any of these problems carries the text the fixture names."""
    return any(expect in message for message in problems)


def _fixture_rows(base: dict, fixtures=None, compiled=None):
    """What each fixture is rejected by, one row each.

    The row carries the fixture's expected text and the problems the
    validator reports about it. The battery is run once and the
    switch-offs filter these rows, so every comparison is over the same
    run.
    """
    import copy

    rows = []
    for field, group in (fixtures if fixtures is not None else REGRESSION_FIXTURES).items():
        for label, mutate, expect in group:
            rec = copy.deepcopy(base)
            try:
                mutate(rec)
            except (KeyError, IndexError, TypeError):
                continue
            problems = list(check_record(rec, "self-test") or [])
            rows.append((field, label, expect, tuple(problems)))
    return tuple(rows)


def _rows_without_key(rows, key: str):
    """The rows with the messages that report one key's presence removed.

    The requirement's own messages are the ones that report the key's
    presence: the key is missing, empty, or whitespace only. A message that
    merely names the key - a rule that reads it - is not the requirement's
    own message and is not removed with it.
    """
    out = []
    for field, label, expect, problems in rows:
        kept = [message for message in problems if not _message_about_key(message, key)]
        out.append((field, label, expect, tuple(kept)))
    return out


def _asserted_rules(rows, compiled) -> dict[int, list[int]]:
    """Which rule each fixture asserts.

    A fixture asserts the rule that owns the message its expected text
    names. That attribution is what the old gate lacked: a rule that
    fires beside another rule is not exercised by the fixture that
    exercises the other one, so it has no assertion and the gate says so.
    """
    asserted: dict[int, list[int]] = {}
    for row_index, (_field, _label, expect, problems) in enumerate(rows):
        for message in problems:
            if expect not in message:
                continue
            owner = _message_owner(message, compiled)
            if owner is None:
                continue
            asserted.setdefault(owner, []).append(row_index)
    return asserted


def _unasserted_indices(base: dict, fixtures=None, compiled=None) -> list[int]:
    """The rules no fixture names.

    A rule the validator can report and no fixture asserts is a rule
    that can be lost without anyone noticing.
    """
    specs = _rule_specs()
    compiled = _compiled_specs(specs) if compiled is None else compiled
    rows = _fixture_rows(base, fixtures, compiled)
    asserted = _asserted_rules(rows, compiled)
    return [index for index in range(len(specs)) if index not in asserted]


def _unasserted_rules(base: dict, fixtures=None, compiled=None) -> list[dict]:
    """The rules no fixture names, each with the text it produces."""
    specs = _rule_specs()
    compiled = _compiled_specs(specs) if compiled is None else compiled
    return [specs[index] for index in _unasserted_indices(base, fixtures, compiled)]


def _message_about_key(message: str, key: str) -> bool:
    """Whether this message is the requirement's own check speaking.

    The requirement's messages are the ones that report the key's presence:
    the key is missing, empty, or whitespace only. A message that merely
    names the key - a rule that reads it - is not the requirement's own
    message and is not removed with it.
    """
    if f"'{key}'" not in message:
        return False
    return any(
        form in message
        for form in (
            f"missing required key '{key}'",
            f"'{key}' is empty",
            f"'{key}' is whitespace only",
        )
    )


def _disturbed_rows(rows, compiled) -> list[tuple[str, str, str, str]]:
    """The rows whose expected text names more than one rule.

    Switching one rule off removes that rule's own messages. A fixture
    that names one rule must then lose its expected text, which is what
    proves the fixture tests that rule and not another one. A fixture
    whose expected text is carried by another rule's message as well does
    not lose it, and the rule it names cannot be told apart from that
    other rule by that fixture: the switch-off changes nothing about what
    the fixture is rejected by. That is the shape the gate refuses.
    """
    specs = _rule_specs()
    asserted = _asserted_rules(rows, compiled)
    # The owner of each message is read once, not once per rule: the
    # switch-off of a rule removes the messages it owns, and the owner of
    # a message does not depend on which rule is being switched off.
    owners = [
        [_message_owner(message, compiled) for message in problems]
        for _field, _label, _expect, problems in rows
    ]
    disturbed: list[tuple[str, str, str]] = []
    for index, spec in enumerate(specs):
        for row_index, (field, label, expect, problems) in enumerate(rows):
            if not _expects_present(problems, expect):
                continue
            if row_index not in asserted.get(index, []):
                continue
            kept = [
                message
                for message, owner in zip(problems, owners[row_index])
                if owner != index
            ]
            if _expects_present(kept, expect):
                disturbed.append(
                    (
                        spec["function"],
                        spec["literal"][:60],
                        label,
                        "the fixture's expected text is carried by another rule's message as well, "
                        "so switching this rule off changes nothing about what the fixture is "
                        "rejected by",
                    )
                )
    return disturbed


def _disturbed_key_rows(rows) -> list[tuple[str, str, str]]:
    """The rows whose expected text survives a requirement's switch-off.

    Switching a requirement's check off removes the messages that report
    that requirement's presence - the ones that say the key is missing,
    empty or whitespace only. A fixture that names one of them must then
    lose its expected text, which is what proves the fixture tests that
    requirement. A
    fixture whose expected text is carried by another message as well does
    not lose it, and the requirement it names cannot be told apart from the
    other one by that fixture: the switch-off changes nothing about what
    the fixture is rejected by. That is the shape the gate refuses.
    """
    disturbed: list[tuple[str, str, str]] = []
    for function, key, _lineno, _end, _helper in _rule_call_sites():
        mutated = _rows_without_key(rows, key)
        for index, (_field, label, expect, problems) in enumerate(rows):
            if not _expects_present(problems, expect):
                continue
            owned = any(
                _message_about_key(message, key) and expect in message for message in problems
            )
            if not owned:
                continue
            if _expects_present(mutated[index][3], expect):
                disturbed.append(
                    (
                        f"{function} {key}",
                        label,
                        "the fixture's expected text is carried by another message as well, so "
                        "switching this requirement's check off changes nothing about what the "
                        "fixture is rejected by",
                    )
                )
    return disturbed


def _ambiguous_key_row(rows):
    """A row whose expected text two requirements' messages carry at once.

    The witness the requirement-level switch-off needs: over a battery
    where every fixture names one message, the switch-off has nothing to
    refuse, and a gate with nothing to refuse is not a gate.
    """
    import itertools

    keys = {key for _function, key, _lineno, _end, _helper in _rule_call_sites()}
    messages: list[tuple[str, str]] = []
    for _field, _label, _expect, problems in rows:
        for message in problems:
            for key in keys:
                if _message_about_key(message, key):
                    messages.append((message, key))
                    break
    for phrase in ("missing required key", "is empty", "is whitespace only"):
        carrying = [(message, key) for message, key in messages if phrase in message]
        for (first, first_key), (second, second_key) in itertools.combinations(carrying, 2):
            if first_key != second_key:
                return (
                    "witness",
                    "a fixture whose expected text names two requirements",
                    phrase,
                    (first, second),
                )
    return None


def _rows_without_call_site(base: dict, site, fixtures=None):
    """The rows the fixture battery produces with one call site's check off.

    The check is switched off at run time rather than in the source, so the
    validator that runs is the one in the tree and the mutation is the only
    difference between the two runs. The unit is the CALL SITE - the place in
    the validator's own source where the key is required, named by the
    function, the key, the lines it is written on and the helper that makes
    it - and not the key: two calls that enforce the same key in different
    functions produce the same message text, and two calls in ONE function
    that enforce the same key are two calls, so only the call site tells
    them apart.

    The switch-off is MESSAGE-LOCAL and VALUE-PRESERVING. The call still
    runs and still returns the value it returned before, so the checks that
    read that value keep running and keep reporting; only the messages the
    call itself produced are dropped. An earlier version SKIPPED the call,
    which changed the value the caller saw: the checks that read it stopped
    running, their messages vanished as well, and a fixture that exercised
    one of those checks was read as exercising this one. The gate measured
    a difference that was not the difference it claimed to measure.
    """
    import copy

    function, key, lineno, end_lineno, helper = site
    original_text = globals()["_text"]
    original_req = globals()["_req"]
    sink: list[str] = []

    def at_site(frame) -> bool:
        return (
            frame.f_code.co_name == function
            and lineno <= frame.f_lineno <= end_lineno
        )

    def text(obj, k, where, problems, _original=original_text):
        if helper == "_text" and at_site(sys._getframe(1)) and k == key:
            _original(obj, k, where, sink)
            return
        return _original(obj, k, where, problems)

    def req(obj, k, where, problems, _original=original_req):
        if helper == "_req" and at_site(sys._getframe(1)) and k == key:
            return _original(obj, k, where, sink)
        return _original(obj, k, where, problems)

    globals()["_text"] = text
    globals()["_req"] = req
    try:
        rows = []
        for field, group in (fixtures if fixtures is not None else REGRESSION_FIXTURES).items():
            for label, mutate, expect in group:
                rec = copy.deepcopy(base)
                try:
                    mutate(rec)
                except (KeyError, IndexError, TypeError):
                    continue
                problems = tuple(check_record(rec, "self-test") or [])
                rows.append((field, label, expect, problems))
        return tuple(rows)
    finally:
        globals()["_text"] = original_text
        globals()["_req"] = original_req


def _scenario_without_call_site_fixtures(base: dict) -> dict:
    """A fixture table with the fixtures that exercise one call removed.

    The witness the requirement-level gate needs: the call is switched off
    in turn, the fixtures that notice it going away are dropped, and the
    call is exercised by nobody, so the gate has to report it.
    """
    import copy

    baseline = _rows_without_call_site(base, ("\x00no-call", "\x00no-call", -1, -1, "\x00"))
    for site in _rule_call_sites():
        switched = _rows_without_call_site(base, site)
        dropped = {
            (row[0], row[1]) for row, other in zip(baseline, switched) if _notices(row, other)
        }
        if dropped:
            table = copy.deepcopy(REGRESSION_FIXTURES)
            for name, group in table.items():
                table[name] = [fixture for fixture in group if (name, fixture[0]) not in dropped]
            return table
    return copy.deepcopy(REGRESSION_FIXTURES)


def _scenario_without_asserting_fixture(base: dict) -> dict:
    """A fixture table in which one rule is asserted by no fixture.

    The witness the rule-level gate needs: the fixture that names the rule
    is dropped, and the rule is then reported by no fixture that names it.
    """
    import copy

    compiled = _compiled_specs()
    rows = _fixture_rows(base)
    asserted = _asserted_rules(rows, compiled)
    for row_indices in asserted.values():
        if len(row_indices) != 1:
            continue
        field, label, _expect, _problems = rows[row_indices[0]]
        table = copy.deepcopy(REGRESSION_FIXTURES)
        table[field] = [fixture for fixture in table[field] if fixture[0] != label]
        return table
    return copy.deepcopy(REGRESSION_FIXTURES)


def _scenario_with_ambiguous_rule() -> dict:
    """A fixture table in which one fixture's expected text names two rules.

    The witness the rule attribution gate needs: the expected text is
    carried by two rules' messages at once, so the rule it names cannot be
    told apart from the other one by that fixture.
    """
    import copy

    table = copy.deepcopy(REGRESSION_FIXTURES)
    table["cases"] = list(table["cases"]) + [
        (
            "a scenario fixture whose expected text names two rules",
            lambda r: r["cases"].__setitem__(0, "first"),
            "the case",
        )
    ]
    return table


def _scenario_with_ambiguous_requirement() -> dict:
    """A fixture table in which one fixture's expected text names two requirements.

    The witness the requirement attribution gate needs: the expected text is
    carried by two keys' messages at once, so the requirement it names cannot
    be told apart from the other one by that fixture.
    """
    import copy

    table = copy.deepcopy(REGRESSION_FIXTURES)
    table["cases"] = list(table["cases"]) + [
        (
            "a scenario fixture whose expected text names two requirements",
            lambda r: (r["cases"][0].__setitem__("id", ""), r.__setitem__("documents", [])),
            "is empty",
        )
    ]
    return table


def _notices(baseline_row, switched_row) -> bool:
    """Whether a fixture notices a check being switched off.

    A fixture notices when the text it expects is carried by a message the
    check produced and is carried by no message once the check is off.
    """
    _field, _label, expect, problems = baseline_row
    if not _expects_present(problems, expect):
        return False
    return not _expects_present(switched_row[3], expect)


def _requirement_coverage_failures(base: dict, fixtures=None) -> list[str]:
    """The call sites no fixture exercises.

    Every call the validator makes is switched off in turn, and the
    fixtures have to notice. A call that no fixture notices is a check that
    can be lost without anyone noticing, and it is reported by the place it
    is made - the function, the key, the lines and the helper - because
    neither the key nor the function and the key together tell two calls
    apart.

    The switch-off is message-local and value-preserving: the call still
    runs and still returns what it returned, so the checks that read that
    value keep reporting, and the only messages that go away are the ones
    the call itself produced. A fixture notices a call when the text it
    expects was carried by a message this call produced and by no message
    that is left once the call is off.
    """
    baseline = _rows_without_call_site(base, ("\x00no-call", "\x00no-call", -1, -1, "\x00"), fixtures)
    failures: list[str] = []
    for site in _rule_call_sites():
        switched = _rows_without_call_site(base, site, fixtures)
        if not any(_notices(row, other) for row, other in zip(baseline, switched)):
            failures.append(f"{site[0]}: {site[1]} (line {site[2]}, {site[4]})")
    return failures


def _ambiguous_row(rows, compiled):
    """A row whose expected text two rules' messages carry at once.

    The witness the mutation gate needs: over a battery where every
    fixture names one rule, the gate has nothing to refuse, and a gate
    with nothing to refuse is not a gate. This builds the shape that
    makes it refuse.
    """
    import itertools

    messages: list[tuple[str, int]] = []
    for _field, _label, _expect, problems in rows:
        for message in problems:
            owner = _message_owner(message, compiled)
            if owner is not None and (message, owner) not in messages:
                messages.append((message, owner))
    for (first, first_owner), (second, second_owner) in itertools.combinations(messages, 2):
        if first_owner == second_owner:
            continue
        shared = ""
        for start in range(len(first)):
            for end in range(start + max(len(shared), 1), len(first) + 1):
                if first[start:end] in second and len(first[start:end]) > len(shared):
                    shared = first[start:end]
        if len(shared) >= 10:
            return ("witness", "a fixture whose expected text names two rules", shared, (first, second))
    return None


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
    ("kind", 2, "58c53e628eab"),
    ("id", 2, "7faf0d26c413"),
    ("resolves_to", 1, "5a6941b6d851"),
    ("verdict", 1, "7819dd454142"),
    ("document", 1, "d8f721cd83a9"),
    ("document_quote", 1, "ab48d51802eb"),
    ("derivation_output", 5, "612065d3c803"),
    ("out_of_scope_site", 1, "a7e80206ba26"),
    ("count", 3, "d72f8c2791b1"),
    ("claims", 6, "c51f1c5ce8f9"),
    ("claim", 1, "4f51b826a484"),
    ("measurement", 1, "00ed45abb0b7"),
    ("disposition", 5, "fa6e24026630"),
    ("disposition_note", 1, "1e3da99ff94e"),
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
    ("cases", 5, "3d113398988d"),
    ("symbols", 1, "b4f6cd6ed25f"),
    ("surface_added", 4, "ccf1d7e9dc85"),
    ("sweep", 3, "a8ce028ca31d"),
    ("conflicts_checked", 4, "a701148b2761"),
    ("class_sweep", 3, "71883839bc12"),
    ("objects_touched", 3, "ddbc49247bbe"),
    ("divergence", 3, "7cd446acc658"),
    ("out_of_scope", 3, "0d9f6f9ccce9"),
    ("reason", 2, "ee6a4be56de0"),
    ("non_members", 5, "f69d9d2a2155"),
    ("location", 4, "bb4a51d775fe"),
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
    ("party_holds", 3, "26004bcc98ad"),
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
    ("layers", 2, "9d48be1332b5"),
    ("layers_note", 1, "ff83ec720122"),
    ("layer", 1, "b6400c391e5c"),
    ("binds", 1, "5eed37e397d6"),
    ("shared_mechanism", 1, "1a4b86144a73"),
    ("implementations", 3, "d5e6f349fafb"),
    ("falsification", 4, "5dba5a400552"),
    ("case", 2, "5a4a72a56029"),
    ("check", 1, "e89be1099328"),
    ("witness", 1, "9ecffd274780"),
    ("outcome", 1, "0020ff9f9082"),
    ("evaluated_at", 1, "e7ac28275744"),
    ("reads", 1, "bd17ae3e0097"),
    ("when_absent", 1, "84162d411430"),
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
    # An empty non-member list is legal and `_req` refuses an empty list, so
    # its presence is checked by hand and the source scan cannot see it.
    "non_members",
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
        "R4" in _section_index((REPO / "rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md").read_text()),
    ),
    (
        "a numbered bold item resolves to its own section",
        "C10.4" in _section_index((REPO / "rfcs/accepted/networking/0985-the-configuration-carrier.md").read_text()),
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


def _rule_call_sites() -> list[tuple[str, str, int, int, str]]:
    """Every check the validator makes, as the call sites a mutation names.

    The unit of the coverage gate is a rule, and a rule's identity is the
    message it produces. The unit of the mutation gate is the CALL that
    produces it - the place in the validator's own source where a key is
    required - because that is the unit that can be switched off.

    A call is named by the function it is made in, the key it requires, the
    lines it is written on and the helper that makes it. The lines and the
    helper are part of the name because two calls in ONE function that
    require the same key are two calls, and a gate that reads the function
    and the key alone cannot tell them apart: a check added under a key
    another check in the same function already enforces is invisible to it.
    """
    import ast as _ast

    tree = _ast.parse(Path(__file__).read_text())
    sites: list[tuple[str, str, int, int, str]] = []
    for node in _ast.walk(tree):
        if not isinstance(node, (_ast.FunctionDef, _ast.AsyncFunctionDef)):
            continue
        if not (node.name.startswith("_check") or node.name == "check_record"):
            continue
        for sub in _ast.walk(node):
            if not isinstance(sub, _ast.Call):
                continue
            if not isinstance(sub.func, _ast.Name) or sub.func.id not in {"_text", "_req"}:
                continue
            if len(sub.args) < 2:
                continue
            key = sub.args[1]
            if isinstance(key, _ast.Constant) and isinstance(key.value, str):
                end = getattr(sub, "end_lineno", sub.lineno) or sub.lineno
                site = (node.name, key.value, sub.lineno, end, sub.func.id)
                if site not in sites:
                    sites.append(site)
    return sites


def _aliased_rules(rules) -> list[tuple[tuple[str, ...], list[str]]]:
    """The rules that produce the same message as another rule.

    A fixture asserts one message. Two rules that produce the same message
    cannot both be tested by one fixture, and the one that is not is the
    one that can be lost without anyone noticing - so the rules must not
    share their message text.
    """
    seen: dict[tuple[str, ...], list[str]] = {}
    for function, chunks in rules:
        seen.setdefault(chunks, []).append(function)
    return [(chunks, fns) for chunks, fns in seen.items() if len(fns) > 1]


def cmd_self_test(fixtures=None, _witnesses=True) -> int:
    """A gate that cannot fail is not a gate. Prove every rule can reject.

    The fixture table can be given, so that a scenario table can be run
    through the whole command: a gate is witnessed by the command it
    lives in refusing a shape that gate exists for, and a witness that
    calls the gate's helper directly proves only the helper.
    """
    import copy

    if fixtures is None:
        fixtures = REGRESSION_FIXTURES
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
            "documented limit has changed - update the record and docs/05-process/fix-protocol.md deliberately rather "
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
    for field, group in fixtures.items():
        for label, mutate, expect in group:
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

    # The requirement level of the coverage gate. The unit is the CALL the
    # validator makes - the place in its own source where a key is
    # required - and not the key: two calls that enforce the same key in
    # different functions produce the same message text, so a check added
    # under a key another check already enforces is invisible to a gate
    # that reads the key alone. Every call is switched off in turn and the
    # fixtures have to notice.
    gate_failures: list[tuple[str, list[str]]] = []
    requirement_failures = _requirement_coverage_failures(base, fixtures)
    if requirement_failures:
        gate_failures.append(
            (
                "these checks are enforced at a call no fixture exercises. A check nobody "
                "exercises is a check that can be lost without anyone noticing:",
                [f"call: {site}" for site in requirement_failures],
            )
        )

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

    # The claims read-back is an enforcement point of its own: a claim whose
    # own document does not carry its sentence must be reported absent. The
    # witness is a record built for the purpose, so that deleting the
    # helper would leave this self-test green and be noticed.
    synthetic = {
        "claims": [
            {
                "document": "CLAUDE.md",
                "document_quote": "a sentence the document does not carry at all",
            },
            {
                "document": "CLAUDE.md",
                "document_quote": "**Stop growing the author side.**",
            },
        ]
    }
    ok, absent_lines, unread_lines, drift_lines = _verify_claim_quotes(
        synthetic, "synthetic", "pending", REPO
    )
    if not absent_lines:
        print(
            "FAIL: the claims read-back did not report a claim whose own document does not carry "
            "its sentence. A rule that is not exercised is a rule that can be lost."
        )
        return 2
    if unread_lines or drift_lines:
        print(
            f"FAIL: the claims read-back reported a witness it should not have: "
            f"{unread_lines or drift_lines}"
        )
        return 2
    if ok != 1:
        print(f"FAIL: the claims read-back verified {ok} witness quote(s), expected 1")
        return 2

    # The document quote is read back from the claim's own document, and that
    # reading has to be able to fail in three ways: a sentence that is there
    # must verify, a sentence that is not there must be reported absent, and a
    # document that cannot be read must be reported unreadable rather than
    # passed. The witnesses are built in a temporary directory, so the check
    # does not depend on a document in the tree that a later edit would move.
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "doc.md").write_text("the sentence the document makes the claim with\n")
        witnesses = [
            (
                "a sentence the document carries",
                {"document": "doc.md", "document_quote": "the sentence the document makes the claim with"},
                "ok",
            ),
            (
                "a sentence the document does not carry",
                {"document": "doc.md", "document_quote": "a sentence the document does not carry"},
                "absent",
            ),
            (
                "a document that cannot be read",
                {"document": "missing.md", "document_quote": "a sentence of any kind"},
                "unreadable",
            ),
        ]
        for label, entry, want in witnesses:
            verdict, detail = _document_quote_verdict(entry, root)
            if verdict != want:
                print(
                    f"FAIL: the document quote witness {label!r} returned {verdict!r}, "
                    f"expected {want!r} ({detail!r})"
                )
                return 2

    # The corpus-level false-positive measurement: citations that are sound
    # must verify. A stricter gate that rejects sound citations is not
    # stricter, it is wrong.
    for authority, quote in KNOWN_GOOD_CITATIONS:
        verdict, detail = _quote_verdict({"authority": authority, "authority_quote": quote}, REPO)
        if verdict != "ok":
            print(f"FAIL: a sound citation did not verify - {authority}: {detail!r}")
            return 2

    # Coverage over rules, not keys, and by attribution rather than by
    # co-firing. Every rule the validator can report must be asserted by a
    # fixture that names its own message. A rule that fires beside another
    # rule is produced by that other rule's fixture, so the old coverage
    # gate was satisfied while nothing tested the rule that fired beside
    # it - and the rule could be deleted with the self-test still green.
    compiled = _compiled_specs()
    unasserted = _unasserted_rules(base, fixtures=fixtures, compiled=compiled)
    if unasserted:
        gate_failures.append(
            (
                "these rules are reported by no fixture that names them. A rule that fires "
                "beside another rule is not exercised by the fixture that exercises the other "
                "one, so a rule nobody asserts can be lost without anyone noticing:",
                [f"{spec['function']}: {spec['literal'][:60]}" for spec in unasserted],
            )
        )

    # The gate is a MUTATION gate: every rule is switched off in turn, and
    # the fixtures have to notice. The switch-off removes that rule's own
    # messages - the ones its own template recognizes - so two rules that
    # share their opening words do not take each other's messages with
    # them, and the fixture that asserts a rule is the one that has to
    # notice it going away.
    battery_rows = _fixture_rows(base, fixtures, compiled)
    disturbed = _disturbed_rows(battery_rows, compiled)
    if disturbed:
        gate_failures.append(
            (
                "a fixture's expected text names more than one rule, so the rule it names "
                "cannot be told apart from the other one by that fixture:",
                [f"{function}: {literal}: {label}: {why}" for function, literal, label, why in disturbed],
            )
        )

    # The mutation gate needs a witness of its own: a check that cannot fail
    # is not a gate. Over a battery where every fixture names one rule the
    # gate has nothing to refuse, so the witness is a row whose expected
    # text two rules' messages carry at once - the shape the gate refuses.
    witness = _ambiguous_row(battery_rows, compiled)
    if witness is None:
        print(
            "FAIL: the battery holds no two messages that share a text, so the mutation gate's "
            "refusal cannot be exercised. A gate whose refusal cannot be reached is not a gate."
        )
        return 2
    if not _disturbed_rows(battery_rows + (witness,), compiled):
        print(
            "FAIL: the mutation gate did not report a fixture whose expected text names two "
            "rules. A gate that cannot fail on the shape it exists for is not a gate."
        )
        return 2

    # The requirement-level switch-off needs a witness of its own, for the
    # same reason: over a battery where every fixture names one message it
    # has nothing to refuse.
    key_witness = _ambiguous_key_row(battery_rows)
    if key_witness is None:
        print(
            "FAIL: the battery holds no two requirement messages that share a text, so the "
            "requirement-level switch-off cannot be exercised. A gate whose refusal cannot be "
            "reached is not a gate."
        )
        return 2
    if not _disturbed_key_rows(battery_rows + (key_witness,)):
        print(
            "FAIL: the requirement-level switch-off did not report a fixture whose expected text "
            "names two requirements. A gate that cannot fail on the shape it exists for is not a "
            "gate."
        )
        return 2

    # The same switch-off at the level of the requirement: every required
    # key the validator enforces is switched off in turn, and the fixture
    # that names that key's own message has to notice it going away.
    disturbed_sites = _disturbed_key_rows(battery_rows)
    if disturbed_sites:
        gate_failures.append(
            (
                "a fixture's expected text is carried by another message as well, so the "
                "requirement it names cannot be told apart from the other one by that fixture:",
                [f"{site}: {label}: {why}" for site, label, why in disturbed_sites],
            )
        )

    if gate_failures:
        print("FAIL: the self-test found checks it cannot pass with:")
        for heading, reasons in gate_failures:
            print(f"  {heading}")
            for reason in reasons:
                print(f"    {reason}")
        return 2

    # The loader must refuse a record that states a key twice: a plain parse
    # keeps the last value, so a record can carry two counts and the check
    # reads one of them and reports the record as complete.
    import tempfile

    with tempfile.TemporaryDirectory() as tmp_dir:
        duplicate = Path(tmp_dir) / "duplicate.yaml"
        duplicate.write_text("id: x\ncount: 1\ncount: 2\n")
        try:
            load(duplicate)
        except Unverifiable:
            pass
        else:
            print(
                "FAIL: the loader read a record that states a key twice. A record whose earlier "
                "value is invisible cannot be checked, and the check must refuse it."
            )
            return 2

    # The gate needs a witness of its own: a check that cannot fail is not a
    # gate. The witness is a fixture table with one fixture removed, and the
    # gate must then report the rule that fixture asserted - if it does not,
    # the comparison cannot tell an asserted rule from an unasserted one.
    # The witness removes every fixture that asserts one chosen rule - the
    # rule with the fewest fixtures asserting it - and the gate must then
    # report that rule. Removing one fixture is not enough when two
    # fixtures assert the same rule.
    witness_rows = _fixture_rows(base, compiled=compiled)
    witness_asserted = _asserted_rules(witness_rows, compiled)
    if not witness_asserted:
        print(
            "FAIL: no fixture asserts any rule. The coverage gate cannot see anything, so it "
            "would pass anything."
        )
        return 2
    witness_rule = min(witness_asserted, key=lambda index: len(witness_asserted[index]))
    witness_labels = {witness_rows[row][1] for row in witness_asserted[witness_rule]}
    reduced = {
        name: [f for f in group if f[0] not in witness_labels]
        for name, group in REGRESSION_FIXTURES.items()
    }
    if witness_rule not in _unasserted_indices(base, reduced, compiled=compiled):
        print(
            "FAIL: the coverage gate did not notice the fixtures that were removed. A gate that "
            "cannot fail on the shape it exists for is not a gate."
        )
        return 2


    # The rules must not share their message text, because a fixture asserts
    # one message: two rules that produce the same message cannot both be
    # tested, and the one that is not is the one that can be lost. The
    # comparison needs a witness of its own - a pair of rules that share a
    # message must be reported.
    aliased = _aliased_rules(_rule_messages())
    if aliased:
        print(
            "FAIL: these rules produce the same message, so a fixture can assert only one of "
            "them and the other can be lost without anyone noticing:"
        )
        for chunks, functions in aliased:
            print(f"  {chunks[0][:60]}: {functions}")
        return 2
    if not _aliased_rules([("a", ("same message",)), ("b", ("same message",))]):
        print(
            "FAIL: the aliased-rule comparison did not see two rules that share a message. A "
            "check that cannot fail on the shape it exists for is not a check."
        )
        return 2

    citation_failures = [label for label, ok in CITATION_FIXTURES if not ok]
    undetected.extend(f"citation: {label}" for label in citation_failures)

    # Every gate needs a witness of its own: a check that cannot fail is
    # not a check. Each gate is witnessed by the WHOLE command refusing a
    # shape that gate exists for, so deleting the gate's refusal leaves the
    # self-test red. A witness that calls the gate's helper directly proves
    # only the helper, and the helper is not what the self-test runs.
    if _witnesses:
        import contextlib
        import io

        scenarios = [
            (
                "requirement-level gate",
                _scenario_without_call_site_fixtures(base),
                "these checks are enforced at a call no fixture exercises",
            ),
            (
                "rule-level gate",
                _scenario_without_asserting_fixture(base),
                "these rules are reported by no fixture that names them",
            ),
            (
                "rule attribution gate",
                _scenario_with_ambiguous_rule(),
                "a fixture's expected text names more than one rule",
            ),
            (
                "requirement attribution gate",
                _scenario_with_ambiguous_requirement(),
                "a fixture's expected text is carried by another message as well",
            ),
        ]
        for label, table, phrase in scenarios:
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                code = cmd_self_test(table, _witnesses=False)
            if code == 0 or phrase not in buffer.getvalue():
                print(
                    f"FAIL: the self-test did not refuse the shape the {label} exists for. A gate "
                    "that cannot fail is not a gate, and a gate nobody watches is not a gate."
                )
                return 2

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
        "by a fixture, by the message they produce - two rules may not share that message, so "
        "every rule has one of its own, and the limits are written down in KNOWN_LIMITS and docs/05-process/fix-protocol.md"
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
            "count": 0,
            "derivation_output": [],
            "non_members": [],
            "layers": [],
            "layers_note": "",
        },
        # The substantive claims the changed documents make about the tree and
        # the corpus, each with the source it rests on and how it was measured.
        "claims": [],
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
