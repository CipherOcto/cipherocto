---
title: Round-23 recurrence analysis — the copies, and the growth engine that kept making them
date: 2026-12-13
branch: next
round: 23
---

**Date:** 2026-12-13
**Branch:** `next`
**Scope:** the item-14 batch (RFC-0137, RFC-0985, the fix record) and the protocol batch.

This is a measurement, not a hunt. It asks three questions: what is happening, why
the fix protocol does not solve it definitively, and what pattern stops it repeating.
Every number below was measured against the tree, not estimated.

## The measurement

**1. Every Substantive finding in rounds 13 to 22 was a copy.**

| Round | The finding                                                                                                                                             |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 20    | a sweep note restated the record's acceptance with the wrong polarity                                                                                   |
| 21    | a sweep site was anchored to a neighbouring section; a changed place had no sweep site; a conformance sentence pointed at a mission that does not exist |
| 22    | a sweep method said it read "the eight amendments" when the document carries nine; it applied a predicate to a member the predicate does not reach      |

Each is a _second statement_ of a fact that lives somewhere else: a note restating
the acceptance, a method restating a count, a row restating a document's state. The
class is not "wrong wording". The class is **a copy that drifted from its original**.

**2. The copy population did not shrink, so the rounds did not converge.**

The protocol drained one or two copies per round. Each round's _fix_ created a fresh
copy: the correction was written into a version-history row, and the next round's row
quoted that row. The standing population stayed flat and the finding rate stayed at
roughly one per round. Ten rounds, ten findings.

This is why "one more round" never closed it. The fix class was **correct the copy**,
which leaves the population unchanged; the class that closes it is **remove the copy**.

**3. The growth engine is the version-history table.**

Measured on the two documents this batch edits:

| Document                     | Version rows | Version bumps | Published commits | Rows per published revision |
| ---------------------------- | ------------ | ------------- | ----------------- | --------------------------- |
| RFC-0984 (untouched control) | 13           | 11            | 12                | 1                           |
| RFC-0985 at HEAD             | 14           | 13            | 13                | 1                           |
| RFC-0985 with this batch     | 18           | 17            | 13                | 1.3                         |
| RFC-0137 (never published)   | 13           | 12            | 0                 | 13                          |

The corpus convention is **one version row per published revision**. The batch was
adding **one row per review round**. That is how the copy population grew: each
round's fix wrote a row, and each row restated the document's state as a narrative
about the previous round.

The confirmed defect is the engine's output. RFC-0985's row 0.3.6 quoted row 0.3.3's
text — that the genesis constant "is not pinned to a literal" and that the anchor is
"§C7.1.2's" — while row 0.3.3 had itself been corrected in round 21 to say it is
"pinned to no literal" and to name §C7.1.1. The two rows contradicted each other, and
the contradiction was created by the round-21 fix.

**4. The quoted predicate had no referent.**

"The literal it is pinned to" appeared in four places: RFC-0985's version row,
CLAUDE.md, the record's derivation and the record's sweep note. Measured across every
commit of RFC-0985: **no revision ever pins a hexadecimal value of 32 bytes or more**,
and the tree carries no retention-chain code (`grep retention-chain/v1 crates/` finds
nothing). §C7.1 pins a _construction_, `BLAKE3-256(RETENTION_CHAIN_DOMAIN ‖
dcs_string(identity))`, not a literal.

So rounds 20 and 21 spent two rounds arguing about the polarity of a predicate that
named nothing. No wording could have won that argument; only removing the predicate
could.

**5. Quote attestation was weaker than it looked.**

The record carries fourteen claims, each with a `document_quote` read back from the
document it names. Re-measured with the validator's own matcher
(`fix-protocol.py:_normalise`, `_quote_present`), thirteen of the fourteen land in
the document **body**. One — "no capability root is derived under that rendering for
that key" — landed only in a version-history row: the claim was attested by a
narrative about a change rather than by the text that carries it.

**6. The sweep never covered the version rows.**

Fifty-five sweep sites, **none** of which mentions a version-history row, while the
batch's own edit grew those rows. The surface where the drift accumulated was outside
the swept population by construction.

## Why the fix protocol does not solve it definitively

The protocol's gates are **form gates**. They check that a record names a
derivation, a member list, a sweep, a falsification and a disposition. They do not
and cannot check that a claim's _population_ is complete, that a quote's predicate
has a referent, or that a method's count matches the set it counts — those are in
`KNOWN_LIMITS`, and the self-test fails if a documented limit stops being a limit.

The author's side grew instead of shrinking. The item-14 record now holds 1450 prose
strings across nineteen field types; 184 of them are verbatim duplicates; 21 of the
55 sweep sites share one identical `asserts` string; 17 prose locations restate the
genesis-constant polarity. Each duplicate is a drift site. Author-side fields do not
reduce the duplicate count — the lens is what finds them, and round 22's finding was
in the _method text_ of the sweep, a field the validator checks for presence only.

The division that holds: **the protocol's job is legibility, the lens's job is
completeness.** A protocol that grew to judge completeness would be a different
instrument, and the one standing here was not built to be one.

## What is applied, and what is left

Applied as edits in this round, before any new review round:

- **A fact lives in one place.** A version row states what changed in the document,
  not what an earlier row says. RFC-0985's four rows are one row (0.3.3) and
  RFC-0137's thirteen rows are one row (0.1.0), because the batch publishes one
  revision each. Each row now quotes no other row.
- **A version history records published revisions.** One row per published revision;
  a document that has never been published carries one row.
- **A quoted predicate names something that exists in the tree.** "The literal it is
  pinned to" is gone from the RFC, the record and CLAUDE.md, replaced by "the
  construction the constant is computed under" — a referent that exists.
- **A sweep covers the surfaces the edit touches.** The two version-history rows are
  closure members (count 54 to 56), two sweep sites describe them, and the
  derivation and the sweep method now state that the version-history tables are read.
- **One claim quote was moved to its home.** The capability-root sentence now lives
  in RFC-0137's body, where the normative text is.
- **Every closure member is bound by a layer.** The two version-history rows sit in
  a fourth layer, "the version histories that record what the change was", so the
  closure's four layers bind all 56 members. The protocol's limit here is now
  written down: a member no layer binds is not caught, and that is the thirteenth
  documented limit, with a self-test fixture that shows it.

Left open, with the reason:

- **The recurrence class is partly mechanical, and a baseline is what makes it a
  gate.** None of the tree's three version lints reads row text: they check
  monotonicity and stranded rows, version-record shapes, and stale revision pins.
  A cross-row copy detector _is_ mechanically expressible — the longest run of
  consecutive words two rows of one table share — and the corpus shows why it
  cannot be a plain gate: **219 row-pairs in 19 documents** share eight or more
  consecutive words, the largest in one file sharing 71, and those published rows
  are indistinguishable in form from this batch's defect class. With the same keyed
  baseline the existing version lints use — keyed on (path, row signature), so a
  fixed row that breaks again reads as new — a lint that flags a **new** row whose
  text overlaps a sibling row would have caught this batch's four rows 0.3.3 to
  0.3.6 by hand, and would fire on future rounds.
- **The other two rules are not mechanical.** "A fact lives in one place" and "a
  quoted predicate names something that exists in the tree" cannot be caught by a
  lint: a sentence that exists nowhere is indistinguishable from a valid quotation
  without a semantic reading of the document's history. That is the lens's work, and
  it is why the copy class needs both a mechanical stop and a reader.
- **The "rows grew without a published revision" form is unjustified.** The corpus
  has no such convention to violate: 178 documents carry 1372 rows, six documents
  carry duplicate rows, and 43 documents' frontmatter version disagrees with their
  highest row. A gate there would flag legitimate history.
- **The Accepted RFCs keep the other reading.** Nine `incompatible` verdicts and
  `divergence: yes` are by design: RFC-0137 is a Draft amendment, and a human
  promotes it.

## What the round-23 lens found in this round's own edits

The lens that judged the round-23 edits returned FAIL with two Substantive
findings, both in the version row this round wrote, and both of the same class the
diagnosis names:

- **F1** — the row quoted a "before" sentence that exists in no revision of
  RFC-0985 and claimed a prior sentence had been corrected. The claim was false
  about the document's earlier state, and the quotation was not verbatim of the
  live text either.
- **F2** — the row said "Nothing else in this RFC changes" while the diff also
  changed the Status line and added **two** dependency rows, and the row itself
  named one of them.

The row was rewritten against `git diff HEAD` rather than against prose, and now
states only what the diff supports. The two changes are the diagnosis applied to
the diagnosis: the row was a copy of the document's state, and it drifted from it
in the first place.

Three smaller findings were fixed with them: the two new closure members were in
no layer (a fourth layer now binds them), and the protocol's `KNOWN_LIMITS` did
not record that a member no layer binds is not caught (that is now the thirteenth
documented limit, with a self-test fixture that shows the record still passes).

## Corpus debt this round did not take

- **38 published version rows** in 38 documents state a fact about another row
  rather than about their own document. They are published and outside this batch.
- **The renderer's length range** is stated in four places: the tree's renderer,
  RFC-0985's body, RFC-0137's body, and the record. They agree today; they are
  copies, and copies drift.
- **43 documents'** frontmatter version disagrees with their highest version row,
  and six carry duplicate rows. Pre-existing, and untouched by this batch.
