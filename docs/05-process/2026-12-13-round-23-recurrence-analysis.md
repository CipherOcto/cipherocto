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

Measured on the two documents this batch edits, and on RFC-0984 as a control.
"Version bumps" is the number of rows above the first; "published commits" is
the number of commits that touched the document and are ancestors of
`origin/next`; the ratio is rows over published commits. Every state named is
a commit, except the one row that names the working tree, and every number in
the table can be read back from the tree.

| Document                                             | Version rows | Version bumps | Published commits | Rows per published revision |
| ---------------------------------------------------- | ------------ | ------------- | ----------------- | --------------------------- |
| RFC-0984 (untouched control)                         | 13           | 12            | 12                | 1.08                        |
| RFC-0985 at `ff318cbbb^` (before this batch)         | 14           | 13            | 13                | 1.08                        |
| RFC-0985 at `ff318cbbb` (the item-14 commit)         | 15           | 14            | 14                | 1.07                        |
| RFC-0985 in the worktree (this batch's text)         | 15           | 14            | 14                | 1.07                        |
| RFC-0137 at `ff318cbbb` (the draft this batch added) | 1            | 0             | 1                 | 1                           |

The working tree of rounds thirteen to twenty-two carried a state no commit
does: RFC-0985 with **18 rows**, seven of them in the `0.3.x` line where the
committed table has four, and RFC-0137 with **13 rows** for a document that had
never been published. Those two numbers are what the table above used to say,
and they are the measurement the diagnosis rests on.

The corpus convention is **one version row per published revision**. The batch was
adding **one row per review round**: RFC-0985's working tree carried 18 rows
for 13 published commits, and RFC-0137's working tree carried 13 rows for a
document that had never been published. That is how the copy population grew:
each round's fix wrote a row, and each row restated the document's state as a
narrative about the previous round.

The confirmed defect is the engine's output. In the working tree of rounds
thirteen to twenty-two, RFC-0985's newest row — 0.3.6, which no commit ever
carried — quoted row 0.3.3's text: that the genesis constant "is not pinned to
a literal" and that the anchor is "§C7.1.2's". Row 0.3.3 had itself been
corrected in round 21 to say it is "pinned to no literal" and to name §C7.1.1.
The two rows contradicted each other, and the contradiction was created by the
round-21 fix.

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

- **The recurrence class is partly mechanical, and the gate is now built.** None of
  the tree's three version lints reads row text: they check monotonicity and
  stranded rows, version-record shapes, and stale revision pins.
  `scripts/lint-version-row-copies.py` reads the row text and reports a row that
  **names another row of its own table**, keyed on (path, row) with a signature
  that carries the reference, so a row edited to name a different sibling reads as
  new and a row edited to name none reads as fixed. Its failure was witnessed on a
  fixture carrying the shape this batch shipped — a newest row quoting the row it
  corrected — and its passage on the shape the batch corrected it to.
- **The class the lint reports is narrow, and the narrowness is the measurement.**
  Three shapes look alike in a version row and only one is a copy: **82 references
  name a sibling row of their own table** (the copy class, carried by 50 rows in 26
  documents — twenty-three Accepted, two Draft, one Final), **9 refer to an earlier
  revision's text** (history — a published revision's text is fixed, so the reference
  cannot drift), and **15 name themselves** (a row saying what it added, in 14 rows
  of 8 documents). The lint reports the first and excludes the other two, and the
  two documents this batch edits carry none of the first shape after this batch's
  amendment.
  Every figure is printed by `python3 scripts/lint-version-row-copies.py --measure`,
  so it is re-read by running the tool rather than taken on trust.
- **The broader overlap form stays a lens question.** A text-overlap rule would
  catch copies that name no row: **4244 row-pairs in 36 documents** share eight or
  more consecutive words, the largest in one file sharing 71, and those published
  rows are indistinguishable in form from this batch's defect class. The limit is
  stated in the lint's own docstring rather than hidden.
- **The other two rules are not mechanical.** "A fact lives in one place" and "a
  quoted predicate names something that exists in the tree" cannot be caught by a
  lint: a sentence that exists nowhere is indistinguishable from a valid quotation
  without a semantic reading of the document's history. That is the lens's work, and
  it is why the copy class needs both a mechanical stop and a reader.
- **The "rows grew without a published revision" form is unjustified.** The corpus
  has no such convention to violate: **203 documents carry a version-history table
  holding 1766 rows**, 43 documents declare a frontmatter version of which 7
  disagree with their highest version row, and 13 documents carry two version
  rows with the same key. A gate there would flag legitimate history. Every one
  of those figures is printed by
  `python3 scripts/lint-version-row-copies.py --measure`, under the lint's own
  scope: the tables its heading rule finds, in the documents under `rfcs/`.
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

- **82 version-row references, carried by 50 rows in 26 documents**, name a sibling
  row of their own table, so the two can contradict each other: the 50 rows the
  lint's baseline records carry those references, and a row that names two
  siblings holds two of them. The debt is carried by the mission
  `missions/open/eighty-two-version-row-references-name-a-sibling-row-of-their-own-table.md`.
  They are published and outside this batch; each is recorded in the tree's
  baseline for `scripts/lint-version-row-copies.py`, which reports a new one and
  fails.
- **4244 row-pairs in 36 documents** share eight or more consecutive words. That is
  the copy class the new lint cannot see, because the copies name no row; the
  limit is stated in the lint's own docstring.
- **The renderer's length range** is stated in four places: the tree's renderer,
  RFC-0985's body, RFC-0137's body, and the record. They agree today; they are
  copies, and copies drift.
- **43 documents'** frontmatter declares a version, of which 7 declare a version
  that disagrees with their highest version row, and 13 carry two version rows
  with the same key. Pre-existing, and untouched by this batch.
