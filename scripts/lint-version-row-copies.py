#!/usr/bin/env python3
"""Version-row copy lint — a version row that quotes another version row.

Per the round-23 recurrence analysis (2026-12-13), a version-history table
that grows one row per review round is a growth engine for copies: each new
row quotes the row it corrected, and the two can contradict each other. RFC-0985
carried four rows for one unpublished batch and its newest row quoted the row it
corrected; the two rows then said opposite things about the same constant.

This lint reads the row text — the three version lints beside it do not — and
reports a row that **names another row of its own table**.

**The class is narrow on purpose.** Two different shapes look alike and are not
alike, and the corpus holds both:

- *A row that names a sibling row of the same table* — "the v2.4 row says X".
  This is the copy class: the named row is rewritten when its revision is
  corrected, so the row that quotes it can contradict it. Measured over
  `rfcs/`: **0 such references** after the 50 baselined rows were rewritten to
  name published revisions instead. The debt was originally **82 references,
  carried by 50 rows, in 26 documents** — twenty-three of them Accepted, two
  Draft (`0856`, `0979`) and one Final (`0909`).
- *A row that refers to an earlier revision's prose* — "the v0.3.0 text refused
  X". This is history, and it cannot drift: a published revision's text is
  fixed, so the reference stays true however the document is edited afterwards.
  Measured over `rfcs/`: **9 such references, in 9 rows of 4 documents**.

Only the first shape is reported. The second is what a version row is for.

**Every figure this docstring quotes is produced by `python3
scripts/lint-version-row-copies.py --measure`,** which runs the same code
paths this lint runs, over the same corpus. A figure that cannot be re-read
by running the tool is a claim, not a measurement.

**A row's text is every cell after the version cell.** The corpus's version
tables are not all three columns wide: **402 of their 1821 rows carry four
cells or more**. In all 402 the last cell is non-empty, and in none of them
does the third cell repeat the last cell; the last cell is one of the row's
longest cells in 372 of them and the third cell is in 19 (one has an empty
third cell). An earlier version
of this lint read a fixed third cell, so it missed the row's text in those
rows, and with it genuine sibling-row references — the gate reported the class
and could not see all of it. The cells are read separately, so a reference is
never found across a boundary the row does not have, and a cell holding an
escaped pipe ("\\|") is not cut in two. Sixteen of the corpus's three-cell rows
hold an escaped pipe, so a splitter that cuts on every pipe reads them as
wider rows than they are.

**Every data row of the table is scanned, not only the rows whose version cell
is a plain version.** The corpus writes that cell in many shapes — a plain
version ("1.7", "v46"), a decorated revision ("1.9.2-r11", "v2.0-Accepted"),
a date ("2026-08-02"), a dash ("—") and a word ("Accept") — and a row is a row
whichever shape it carries. A rule that read only the plain shapes never
scanned the decorated ones, so a copy sitting in a decorated row was invisible
to it: **ten of the corpus's original copies sat in a decorated row, in six
documents** (RFC-0009, RFC-0853, RFC-0957, RFC-0959, RFC-0969 and
RFC-0010-v17); all are rewritten with the rest of the baselined debt. The
table's header row and separator row are found structurally — the header
is the row above the separator — so no row is skipped because its key does
not look like a version.

**What separates the two is the noun the version reference attaches to.** A
version attached to "row" names a row of the version-history table — a claim
the table holds, rewritten when its revision is corrected. A version attached
to the document's "text", "wording" or "section" names a published revision's
fixed prose. A version attached to a *data* table's row ("the v0.2.8 table
row") names that table as it stood in an earlier revision, so it is history
too, and it is not this class. A version attributed to another document
("RFC-0856's 1.5.0 row") names that document's row, and is not reported
either.

**How far the rule reaches.** The version and the word "row" are bound
together by a short phrase, not by adjacency alone: "the v2.4 row",
"v1.8.0's row", "v0.15's own row", "the v2.1 VH row", "the 1.4.0 row's",
"row 1.9.2-r8". Up to two words may stand between them. That width is a
choice, and `--measure` prints the population the rule finds at each width:
**47 references at no intervening word, 62 at one, 64 at two, 65 at three and
65 at four** before the debt was fixed — so the population stopped growing at
three words, and the rule's width of two left one reference unreached. After
the rewrite `--measure` reports 0/0/0/1/1 at those widths, leaving one reference
each at three and four words outside the rule's width of two. A version attributed to another
document ("RFC-0856's 1.5.0 row") is a citation and is not reported.

**The plural form is this class too.** A row may name several siblings at
once — "the 1.2.0, 1.4.0 and 1.6.0 rows", "the rows for v0.14, v0.15, v0.16
and v0.17", "prior version rows 0.2-0.5/1.1/1.2.0/1.2.1" — and a rule that
reads only the singular form cannot see that shape at all. **Fifteen of the
corpus's original copies were made in the plural form, in four documents.** The rule
reports a plural list of **two or more** versions, in either order, because a
single version followed by "rows" is attributive: "the v1.0 rows" means the data
rows of the v1.0 wire form, not the version-history row named 1.0.

**A phrase that redirects the noun to another table is history.** "the v0.2.8
table row" names a data table's row as it stood in an earlier revision, so the
words between the version and "row" are read: a phrase naming a table or a
data set is not this class, and the reference is not reported. The redirect is
read on both sides of the noun — "the v0.2.8 table row" names the table
before the row and "the 1.0 row of the other table" names it after — and the
phrase after the noun must BEGIN there, so it binds the row and not some
other subject: "the v45 row says X, as recorded in the results table" names a
sibling row, and "the v45 row says X. It is repeated in the table of results"
names one too. The word must also be a noun and not an adjective, so "the v1.2
data-driven row" is a row of this table and not a row of a data table, while
"the v1.2 data-table row" names the table; and it must be a word of its own,
so "the v1.2 metadata row" names no table. A phrase that names THIS
document's version-history table is not a redirect either: "the v1.2 version
history row" is a copy of a sibling row, as is "the v1.2 row of this table".
**One redirect-excluded reference is in the corpus**, in RFC-0985's row 0.2.9,
and `--measure` prints the count.

**A version is a version in either order.** The corpus writes a row's key as an
integer with no dot — bare ("45") or v-prefixed ("v45") — in **eighteen of the
203 documents that carry a version-history table**, in seventeen of them
wholly so, and in eight of them the key carries no "v" at all; the largest
such key in the corpus is 69, and the table that carries it holds 57 rows.
So "the 45 row" and "row 45" both name a sibling row there, and the rule
reads both. A bare integer that names no row of the same table is a count,
and the caller drops it as a citation.

**An attribution to another document is not a copy.** "RFC-0856's 1.5.0 row"
names that document's row, and so does "RFC-0856 1.2.0 row": the attribution
is read with or without the possessive, because the corpus writes it both ways.

A row may also name a version that is **not** a row of its own table — another
document's revision. That is a citation, not a copy, and it is not reported.

**The baseline is keyed on (path, row), not on path.** A path-only baseline
would make a *new* reference in an already-known file invisible — the same
defect `scripts/lint-rfc-type-refs.py` documents at length. The signature is the
reference the row makes, so a row edited to name a different sibling reads as
new, and a row edited to name none reads as fixed and is reported stale.

A row that merely repeats a sibling's wording without naming it is **not**
reported: the corpus holds **4246 row-pairs in 37 documents** that share eight
or more consecutive words, the largest sharing 71, so a text-overlap rule would
report published history. That shape is a copy this lint cannot see, and the
limit is stated rather than hidden; the decision on the overlap class is
recorded in mission
`eighty-two-version-row-references-name-a-sibling-row-of-their-own-table`. The measurement is reproducible, and
`--measure` computes it: take every unordered pair of rows of the SAME Version
History table in `rfcs/`, take each row's text as every cell after its key
cell, join those cells with a space, split the result on whitespace, and score
the pair by the longest run of consecutive identical tokens.

**A document is scanned through every Version History heading it carries,**
not only the first. RFC-0011 holds a Changelog near its top and a Version
History near its bottom, and a document whose heading is written at level one
(RFC-0114) is scanned too. A heading written in a shape this lint does not
recognise leaves that document's table unscanned, which is a limit of this
rule's reach rather than a claim that the document holds no copy. Measured
over `rfcs/`, no heading that names a version history or a changelog is
outside the shapes this lint reads, so no document's table is unscanned for
that reason today; the limit is stated here rather than hidden.

Run: python3 scripts/lint-version-row-copies.py [--strict] [--write-baseline]
     python3 scripts/lint-version-row-copies.py --measure

**This gate is witnessed on fixtures committed in the tree.** A gate that has
never been seen to fail is not known to fail, so the corpus under
`scripts/lint-version-row-copies-fixtures/shipped/` carries the shape this
lint exists to catch — a newest row quoting the row it corrected — and the
lint MUST fail on it, while the corpus under
`scripts/lint-version-row-copies-fixtures/corrected/` carries the shape it is
corrected to — a newest row stating what changed — and the lint MUST pass on
it. Each corpus carries an empty baseline, so a finding in it is a new
finding, and the Lint workflow runs both on every push.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RFC_ROOT = ROOT / "rfcs"
BASELINE_PATH = Path(__file__).resolve().parent / "lint-version-row-copies-baseline.txt"

# The Version History heading is written in several shapes across this corpus:
# bare, numbered, and each of those with a leading section sign — the sign may
# lead or follow the number. The same four shapes `lint-version-history-order.py`
# reads, so the two lints agree on where a table begins. RFC-0114 writes its
# heading at level one, so the level is `#` or more.
#
# A heading that is NOT one of these shapes leaves the document's table
# unscanned, which is a limit of this rule's reach rather than a claim that the
# document holds no copy. The limit is stated in the docstring above.
VH_HEADING = re.compile(
    r"^#{1,6}\s*(?:§)?(?:\d+(?:\.\d+)*\.?\s*)?(?:§)?(?:Version History|Changelog)\s*$",
    re.M,
)

# A version token: dotted ("0.2.8", "2.4") or v-prefixed ("v45", "v0.2.8"),
# with an optional revision suffix ("1.9.2-r8"). A bare integer without the
# "v" is a count, not a version.
#
# A hyphen introduces a revision suffix only when what follows it is NOT
# itself a version. "1.9.2-r8" names one revision, but "0.2-0.5" is a RANGE
# of two versions, and a range is read as two items in a list. The lookahead
# is what tells them apart.
REVISION_SUFFIX = r"-(?!\d+(?:\.\d+)*\b)[\w.]+"

# A version token for the plural list.
VERSION_TOKEN = (
    r"(?:v\d+(?:\.\d+)*(?:" + REVISION_SUFFIX + r")?"
    r"|\d+\.\d+(?:\.\d+)*(?:" + REVISION_SUFFIX + r")?)"
)

# The token for the singular forms, and it admits a BARE integer.
#
# The corpus writes a row's key as an integer with no dot — bare ("45") or
# v-prefixed ("v45") — in eighteen of the 203 documents that carry a
# version-history table, and in eight of those the key carries no "v" at all.
# A reference to such a key is a reference to a sibling row, and a rule that
# refused a bare integer would miss the copies in those eight tables. A bare
# integer that names no row of the same table is a count, and the caller drops
# it as a citation, so admitting the token costs a count nothing.
#
# The token is the SAME in both orders of the singular rule. A rule that
# read a bare integer in one order and not in the other reported a class
# that depended on which way the sentence was written.
VERSION_BARE = r"v?\d+(?:\.\d+)*(?:" + REVISION_SUFFIX + r")?"

# A row key that is an INTEGER with no dot — bare ("45") or v-prefixed
# ("v45"). The census of these keys is what the rule's reach rests on, and
# `--measure` prints it: the rule admits such a token, so the population of
# tables written that way is the population the rule can reach.
INTEGER_KEY = re.compile(r"^v?\d+$", re.IGNORECASE)

# The same key written with no "v" at all.
DIGIT_KEY = re.compile(r"^\d+$")

# The words that may stand between a version and the word "row". A version
# binds to a row through a short phrase: "the v2.4 row", "v1.8.0's row", "v0.15's
# own row", "the v2.1 VH row". Two words is the reach; three is prose that
# happens to contain both, and the population stops growing there.
BINDING = r"((?:\s+[\w'-]+){0,2}?)"

# The same rule, bound to a FIXED number of intervening words. The reach of the
# rule is a choice, and a choice the reader cannot check is a claim: the
# population this rule finds is measured at each width, so the width at which
# it stops growing is a measurement rather than an assertion.
def names_row_within(words: int) -> re.Pattern[str]:
    """The singular rule, bound to at most `words` intervening words."""
    binding = r"((?:\s+[\w'-]+){0,%d}?)" % words
    return re.compile(
        r"(?P<v1>" + VERSION_BARE + r")(?P<poss1>'s)?(?P<after>" + binding + r")"
        r"\s+row(?P<poss2>'s)?\b"
        r"|\brow(?P<poss3>'s)?(?P<before>" + binding + r")"
        r"\s+(?P<v2>" + VERSION_BARE + r")\b",
        re.IGNORECASE,
    )


NAMES_ROW_BY_WIDTH = {width: names_row_within(width) for width in range(0, 5)}

# Form A: a version, optionally possessive, then the word "row".
#
# The noun is the SINGULAR "row". A plural "rows" after a single version is
# attributive — "the v1.0 rows" means the data rows of the v1.0 wire form, not
# the version-history row named 1.0 — so the plural forms are listed
# separately below.
NAMES_ROW = re.compile(
    r"(?P<v1>" + VERSION_BARE + r")(?P<poss1>'s)?(?P<after>" + BINDING + r")"
    r"\s+row(?P<poss2>'s)?\b"
    r"|\brow(?P<poss3>'s)?(?P<before>" + BINDING + r")"
    r"\s+(?P<v2>" + VERSION_BARE + r")\b",
    re.IGNORECASE,
)

# The words that REDIRECT the noun to a table other than the version-history
# table. "the v0.2.8 table row" names a data table's row as it stood in an
# earlier revision, so it is history and not this class.
#
# The word must be a NOUN, not an adjective: "the v1.2 data-driven row" names
# a row of this table whose text is data-driven, and a rule that matched the
# "data" inside the compound excluded a genuine copy of a sibling row. A word
# followed by a hyphen is an adjective ("data-driven", "table-driven") and
# does not name a table; a word followed by anything else is one ("data
# table", "data-table"), and both spellings name the table.
#
# The word must also be a word of its own: "metadata" ends with the letters
# "data" and names no table, so the word must not be preceded by a word
# character. A hyphen may precede it, because "data-table" names a table.
REDIRECT_WORD = r"(?<![\w])(?:table|data)(?![\w-])"
REDIRECT = re.compile(REDIRECT_WORD, re.IGNORECASE)

# The redirect that stands AFTER the noun. It must BIND the noun: the phrase
# begins at the noun and is a prepositional phrase naming the table.
#
# A window of words would reach past the noun's own clause into the next
# sentence, and a prepositional phrase anywhere in such a window binds
# whatever subject it follows and not the row: "the v45 row says X, as
# recorded in the results table" names a sibling row, and "the v45 row says
# X. It is repeated in the table of results" names one too.
TRAILING_REDIRECT = re.compile(
    r"\s*(?:of|in|from|within)\s+(?:\S+\s+){0,3}?\S*?" + REDIRECT_WORD,
    re.IGNORECASE,
)

# A phrase that names THIS document's version-history table is not a redirect:
# it names a row of the table the reference sits in, which is a copy. "the
# v1.2 version history row" is a copy of a sibling row, and "the v1.2 table
# row" is a reference to a data table's row.
#
# The demonstrative is covered as well: "the v1.2 row of this table" names a
# row of the table the sentence sits in, which is a copy, and a rule that
# read it as a redirect dropped it.
VERSION_HISTORY_TABLE = re.compile(
    r"version[\s-]*history|\bvh\b|changelog|revision\s*log|\bthis\s+table\b",
    re.IGNORECASE,
)

# The plural forms: a LIST of versions bound to a plural "rows".
#
# Form D: the list comes first — "the 1.2.0, 1.4.0 and 1.6.0 rows".
# Form C: the noun comes first — "the rows for v0.14, v0.15, v0.16 and v0.17",
# and "prior version rows 0.2-0.5/1.1/1.2.0/1.2.1".
#
# A list must name at least TWO versions, or it is not a list of siblings: a
# single version followed by "rows" is the attributive shape above, and a
# count of data rows ("20 rows") is not a version reference at all.
LIST_SEPARATOR = r"(?:,|/|&|\band\b|\bor\b|-)"
LIST = r"((?:" + VERSION_TOKEN + r")(?:\s*" + LIST_SEPARATOR + r"\s*(?:" + VERSION_TOKEN + r"))+)"

NAMES_ROWS_AFTER = re.compile(LIST + r"\s+rows\b", re.IGNORECASE)
NAMES_ROWS_BEFORE = re.compile(
    r"\brows\b(?:\s+(?:for|of|in|from|at|on|named|titled|called))?\s+" + LIST,
    re.IGNORECASE,
)

# One item of a list: a version token.
ITEM = re.compile(VERSION_TOKEN, re.IGNORECASE)

# A version reference attributed to ANOTHER document ("RFC-0856's 1.5.0 row")
# names that document's row, not a row of the table the reference sits in.
#
# The attribution is read with or without the possessive apostrophe. The
# corpus writes it both ways — "RFC-0856's 1.5.0 row" and "RFC-0856 1.2.0
# row" — and a rule that required the apostrophe reported the second as a
# copy of a sibling row of the version-history table, which it is not.
ANOTHER_DOCUMENT = re.compile(
    r"RFC-\d{4}[A-Za-z0-9-]*(?:'s)?\s*$", re.IGNORECASE
)


def cells_of(line: str) -> list[str]:
    """The cells of a pipe row, split on UNESCAPED pipes only.

    A cell may hold an escaped pipe ("\\|"), which GFM renders as a literal
    pipe inside the cell. Splitting on every pipe would cut such a cell in
    two, and a reference that straddles the cut would be missed.
    """
    body = line.strip()
    if body.startswith("|"):
        body = body[1:]
    if body.endswith("|"):
        body = body[:-1]
    cells: list[str] = []
    current: list[str] = []
    index = 0
    while index < len(body):
        char = body[index]
        if char == "\\" and index + 1 < len(body):
            current.append(body[index : index + 2])
            index += 2
            continue
        if char == "|":
            cells.append("".join(current).strip())
            current = []
            index += 1
            continue
        current.append(char)
        index += 1
    cells.append("".join(current).strip())
    return cells


def is_separator(cells: list[str]) -> bool:
    """True when a pipe row is a table separator ("| --- | --- |")."""
    return bool(cells) and all(set(cell) <= set("-: ") for cell in cells)


def normalise_key(key: str) -> str:
    """A row key in the form a reference names it.

    The corpus writes a row's key as "v46" and a reference to it as "the v45
    row", so the "v" belongs to the spelling, not to the identity. A key that
    is a bare date ("2026-08-02") and a decorated revision ("1.9.2-r11") keep
    their shape: only a leading "v" in front of a digit is dropped.
    """
    return re.sub(r"^v(?=\d)", "", key.strip(), flags=re.IGNORECASE)


def table_rows(pipe_rows: list[list[str]]) -> list[tuple[str, list[str]]]:
    """The data rows of a table, given its pipe rows in order.

    A table's header is the pipe row immediately above its separator, so the
    header is found structurally rather than by guessing what a version cell
    looks like. The corpus writes the version cell as a plain version ("1.7"),
    a decorated revision ("1.9.2-r11"), a date ("2026-08-02"), a dash ("—")
    and a word ("Accept"), and a row is a row whichever shape it carries.
    """
    rows: list[tuple[str, list[str]]] = []
    for index, cells in enumerate(pipe_rows):
        if is_separator(cells):
            # The row above a separator is the header; drop it too.
            if rows:
                rows.pop()
            continue
        rows.append((cells[0], cells[1:]))
    return rows


def history_tables(text: str) -> list[list[tuple[str, list[str]]]]:
    """Every Version History table of a document, as a list of tables.

    Each table is a list of (key, texts) rows. A document may hold more
    than one such table — RFC-0011 carries a Changelog near its top and a
    Version History near its bottom — and a row is judged against the table it
    sits in, not against the union of the document's tables.

    Each table is bounded the way `lint-version-history-order.py` bounds it:
    once a data row has been seen, the first line that is neither blank nor a
    pipe row ends the section.

    A row's key is its first cell, verbatim. The corpus writes that cell in
    many shapes — a plain version ("1.7", "v46"), a decorated revision
    ("1.9.2-r11", "v2.0-Accepted"), a date ("2026-08-02") and a word
    ("Accept") — and a row is a row whichever shape it carries, so every data
    row is scanned. The header row and the separator row are not rows.

    A row's text is EVERY cell after the key cell, not a fixed third one.
    The corpus's version tables are not all three columns wide, so reading only
    the third cell missed the row's text entirely in the wide rows. The cells
    are returned separately rather than joined, so a reference cannot be found
    across a cell boundary that the row does not have.
    """
    tables: list[list[tuple[str, list[str]]]] = []
    for match in VH_HEADING.finditer(text):
        pipe_rows: list[list[str]] = []
        for line in text[match.end() :].split("\n"):
            if not line.strip():
                # A blank line does not end the section; only a line that is
                # neither blank nor a pipe row does.
                continue
            if not line.startswith("|"):
                if pipe_rows:
                    break
                continue
            pipe_rows.append(cells_of(line))
        rows = table_rows(pipe_rows)
        if rows:
            tables.append(rows)
    return tables


def redirect_binding(match: re.Match[str], text: str) -> tuple[str, str]:
    """The words that redirect a reference's noun to another table, and where.

    A reference names a row of the version-history table unless a phrase
    nearby says it names a row of ANOTHER table. The phrase can stand on
    either side of the noun — "the v0.2.8 table row" puts it before, "the
    1.0 row of the other table" puts it after — so both sides are read, and
    the side the redirect was found on is returned with it.

    A phrase that names THIS document's version-history table is not a
    redirect: it names a row of the table the reference sits in, which is a
    copy, and it is reported.
    """
    binding = match.group("after") or match.group("before") or ""
    if REDIRECT.search(binding) and not VERSION_HISTORY_TABLE.search(binding):
        return binding, "before"
    # The trailing redirect is anchored at the noun: the phrase must BEGIN
    # there, so it cannot reach past the noun's own clause into the next
    # sentence, and a prepositional phrase that binds a different subject
    # does not sit at the noun.
    trailing = TRAILING_REDIRECT.match(text, match.end())
    if trailing and not VERSION_HISTORY_TABLE.search(trailing.group(0)):
        return trailing.group(0), "after"
    return "", ""


def references_by_form(text: str) -> dict[str, list[tuple[str, str]]]:
    """Every version-row reference the row's text makes, keyed by its form.

    A reference to a version that is not a row of this table is a citation to
    another document's revision, and the caller drops it.

    The two forms are kept apart because they are different shapes of the
    class, and the corpus holds both: the singular ("the v2.4 row") and the
    plural ("the 1.2.0, 1.4.0 and 1.6.0 rows").
    """
    found: dict[str, list[tuple[str, str]]] = {"singular": [], "plural": []}
    for match in NAMES_ROW.finditer(text):
        version = match.group("v1") or match.group("v2")
        if version is None:
            continue
        # A row's key is written with or without its "v" ("v46" and "46" are
        # the same row), so a reference is normalised the same way.
        version = normalise_key(version)
        # A phrase that redirects the noun to another table ("the v0.2.8 table
        # row") names that table as it stood in an earlier revision, so it is
        # history and not this class.
        if redirect_binding(match, text)[0]:
            continue
        found["singular"].append((version, match.group(0)))
    for pattern in (NAMES_ROWS_AFTER, NAMES_ROWS_BEFORE):
        for match in pattern.finditer(text):
            phrase = match.group(0)
            for token in ITEM.findall(match.group(1)):
                found["plural"].append((normalise_key(token), phrase))
    return found


def references(text: str) -> list[tuple[str, str]]:
    """Every version-row reference the row's text makes, as (version, phrase).

    A reference to a version that is not a row of this table is a citation to
    another document's revision, and the caller drops it.
    """
    found = references_by_form(text)
    return found["singular"] + found["plural"]


def findings_for(path: Path) -> list[tuple[str, str, str, str]]:
    """The references this document's rows make to a sibling row.

    Returns (site, signature, version, phrase) tuples, one per reference.
    """
    text = path.read_text(encoding="utf-8", errors="replace")
    found: list[tuple[str, str, str, str]] = []
    for rows in history_tables(text):
        if len(rows) < 2:
            continue
        keys = {normalise_key(key) for key, _ in rows}
        for key, cell_texts in rows:
            normalised = normalise_key(key)
            for cell_text in cell_texts:
                for referenced, phrase in references(cell_text):
                    if referenced not in keys:
                        # Another document's revision, or a version this table
                        # does not carry: a citation, not a copy.
                        continue
                    if referenced == normalised:
                        # A row naming itself is the row saying what it added,
                        # which is what a version row is for.
                        continue
                    if ANOTHER_DOCUMENT.search(cell_text[: cell_text.find(phrase)]):
                        # "RFC-0856's 1.5.0 row" names another document's row,
                        # even when the version happens to be a row of this
                        # table too.
                        continue
                    site = f"{path.relative_to(ROOT)}:{normalised}"
                    signature = f"{referenced}|{phrase.strip().lower()}"
                    found.append((site, signature, normalised, phrase))
    return found


def read_baseline(path: Path) -> dict[str, str]:
    """A baseline file as {site: signature}. A missing baseline is empty."""
    entries: dict[str, str] = {}
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            site, _, signature = line.partition("\t")
            entries[site] = signature
    return entries


def write_baseline(path: Path, findings: dict[str, str]) -> None:
    path.write_text(
        "\n".join(f"{site}\t{signature}" for site, signature in sorted(findings.items()))
        + ("\n" if findings else ""),
        encoding="utf-8",
    )


# A version token immediately followed by the document's "text", "wording" or
# "section" names a published revision's fixed prose, which is history rather
# than a copy. The version token must be dotted or v-prefixed, so an RFC
# number ("0985 section") is not a version.
NAMES_TEXT = re.compile(
    r"\b(v\d+(?:\.\d+)*|\d+\.\d+(?:\.\d+)*)\s+(text|wording|section)\b",
    re.IGNORECASE,
)

# The rule's reach is measured by the population it finds at each binding
# width, printed by `--measure`. The population the rule EXCLUDES is measured
# too: a version that names a row of ANOTHER table is history, not a copy, and
# the count of those exclusions is a number the tool produces rather than a
# sentence beside the code.


def longest_shared_run(a: list[str], b: list[str], width: int) -> int:
    """The longest run of consecutive identical tokens shared by a and b.

    A run shorter than `width` is not counted at all, so the search only
    visits the token windows that can carry a run of that length.
    """
    if len(a) < width or len(b) < width:
        return 0
    index: dict[tuple[str, ...], list[int]] = {}
    for start in range(len(a) - width + 1):
        index.setdefault(tuple(a[start : start + width]), []).append(start)
    best = 0
    for start in range(len(b) - width + 1):
        for other in index.get(tuple(b[start : start + width]), ()):
            run = width
            while (
                other + run < len(a)
                and start + run < len(b)
                and a[other + run] == b[start + run]
            ):
                run += 1
            if run > best:
                best = run
    return best


# A row key that is a plain version, with nothing else in it ("1.7", "v46").
# A key that is not one of these is DECORATED — a revision suffix ("1.9.2-r11"),
# a date ("2026-08-02"), a dash ("—") or a word ("Accept") — and a copy
# sitting in a decorated row is a copy.
PLAIN_VERSION = re.compile(r"^v?\d+(?:\.\d+)*$", re.IGNORECASE)


def frontmatter_version(text: str) -> str | None:
    """The version a document's frontmatter declares, or None.

    A document that does not open with a frontmatter block, or whose block
    carries no `version:` line, declares no version.
    """
    if not text.startswith("---"):
        return None
    end = text.find("\n---", 3)
    if end == -1:
        return None
    match = re.search(r"^version:\s*(\S+)\s*$", text[:end], re.M)
    if not match:
        return None
    return match.group(1).strip('"')


def version_parts(key: str) -> tuple[int, ...] | None:
    """A row key as the numbers it names, or None when it names no version."""
    try:
        return tuple(int(part) for part in key.lstrip("vV").split("."))
    except ValueError:
        return None


def document_status(path: Path) -> str:
    """The RFC status a document's directory carries."""
    relative = str(path.relative_to(ROOT))
    for status in ("accepted", "draft", "final", "archived", "planned"):
        if relative.startswith(f"rfcs/{status}/"):
            return status.capitalize()
    return "other"


def measure(paths: list[Path]) -> None:
    """Print the measurements this lint's docstring quotes.

    Every figure the docstring states is produced here, by this code, over
    this corpus. A figure that cannot be re-measured by running the tool is a
    claim, not a measurement.
    """
    copy_refs = 0
    copy_rows: set[tuple[str, str]] = set()
    copy_docs: set[str] = set()
    citation_refs = 0
    history_refs = 0
    history_docs: set[str] = set()
    history_rows_seen: set[tuple[str, str]] = set()
    self_refs = 0
    redirect_refs = 0
    redirect_rows: set[tuple[str, str]] = set()
    redirect_docs: set[str] = set()
    redirect_kinds: dict[str, int] = {"before": 0, "after": 0}
    rows_scanned = 0
    wide_rows = 0
    wide_last_nonempty = 0
    wide_third_empty = 0
    wide_third_equals_last = 0
    wide_last_longest = 0
    wide_third_longest = 0
    three_cell_rows = 0
    three_cell_escaped = 0
    integer_key_documents: set[str] = set()
    integer_key_only_documents: set[str] = set()
    digit_key_documents: set[str] = set()
    integer_key_max = 0
    integer_key_max_document = ""
    integer_key_max_rows = 0
    self_rows: set[tuple[str, str]] = set()
    self_documents: set[str] = set()
    copy_status: dict[str, set[str]] = {}
    tables: list[tuple[str, list[tuple[str, list[str]]]]] = []
    decorated_copies = 0
    decorated_documents: set[str] = set()
    plural_copies = 0
    plural_documents: set[str] = set()
    frontmatter_documents = 0
    frontmatter_disagree = 0
    duplicate_row_documents: set[str] = set()
    unmatched_headings = 0
    saturation: dict[int, int] = {width: 0 for width in NAMES_ROW_BY_WIDTH}
    for path in paths:
        text = path.read_text(encoding="utf-8", errors="replace")
        # A heading that names a version history or a changelog but is not in
        # one of the shapes this lint reads leaves that document's table
        # unscanned. The docstring states the count; it is measured here.
        # A line inside a fenced code block is not a heading, so the fences
        # are tracked and skipped.
        in_fence = False
        for line in text.split("\n"):
            stripped = line.strip()
            if stripped.startswith("```") or stripped.startswith("~~~"):
                in_fence = not in_fence
                continue
            if in_fence or not stripped.startswith("#"):
                continue
            if not re.search(r"version history|changelog", stripped, re.IGNORECASE):
                continue
            if not VH_HEADING.match(stripped):
                unmatched_headings += 1
        found = history_tables(text)
        if not found:
            continue
        tables.append((str(path.relative_to(ROOT)), found))
        # The document's frontmatter version, compared with its highest row.
        declared = frontmatter_version(text)
        row_keys = [normalise_key(key) for rows in found for key, _ in rows]
        if len(set(row_keys)) != len(row_keys):
            duplicate_row_documents.add(str(path.relative_to(ROOT)))
        # The census of INTEGER keys — a key that is an integer with no dot,
        # bare ("45") or v-prefixed ("v45"). The rule admits such a token,
        # so the size of that population is what the rule's reach rests on.
        # It is measured here, per document, over the document's own keys.
        raw_keys = [key.strip() for rows in found for key, _ in rows]
        integer_keys = [key for key in raw_keys if INTEGER_KEY.match(key)]
        if integer_keys:
            relative = str(path.relative_to(ROOT))
            integer_key_documents.add(relative)
            if len(integer_keys) == len(raw_keys):
                integer_key_only_documents.add(relative)
            if any(DIGIT_KEY.match(key) for key in integer_keys):
                digit_key_documents.add(relative)
            # The largest such key in the corpus, and the document that holds
            # it. The docstring names that document, so the number is
            # printed here rather than typed there.
            largest = max(int(key.lstrip("vV")) for key in integer_keys)
            if largest > integer_key_max:
                integer_key_max = largest
                integer_key_max_document = relative
                integer_key_max_rows = len(raw_keys)
        if declared is not None:
            frontmatter_documents += 1
            versions = [
                parts
                for parts in (version_parts(key) for key in row_keys)
                if parts is not None
            ]
            if versions:
                highest = max(versions)
                if declared.lstrip("vV") != ".".join(str(part) for part in highest):
                    frontmatter_disagree += 1
        for rows in found:
            versions = {normalise_key(key) for key, _ in rows}
            for key, cells in rows:
                version = normalise_key(key)
                decorated = not PLAIN_VERSION.match(key.strip())
                rows_scanned += 1
                if len(cells) + 1 >= 4:
                    wide_rows += 1
                    # The honest measurement of "where the row's text sits".
                    # The docstring once claimed the text sits in the last
                    # cell of EVERY wide row, which the counter did not
                    # establish: it compared the third cell with the last and
                    # called the difference a fact about where the text sits.
                    # The cells are compared by length instead, and the
                    # counts of each outcome are printed.
                    lengths = [len(cell.strip()) for cell in cells]
                    longest = max(lengths)
                    if cells[-1].strip():
                        wide_last_nonempty += 1
                    if not cells[1].strip():
                        wide_third_empty += 1
                    if cells[1].strip() and cells[1].strip() == cells[-1].strip():
                        wide_third_equals_last += 1
                    if lengths[-1] == longest:
                        wide_last_longest += 1
                    if lengths[1] == longest:
                        wide_third_longest += 1
                if len(cells) + 1 == 3:
                    three_cell_rows += 1
                    if any("\\|" in cell for cell in cells):
                        three_cell_escaped += 1
                for cell in cells:
                    for referenced, phrase in references(cell):
                        if referenced == version:
                            self_refs += 1
                            self_rows.add((str(path.relative_to(ROOT)), version))
                            self_documents.add(str(path.relative_to(ROOT)))
                            continue
                        if referenced not in versions:
                            # A reference to a revision this table does not
                            # carry: a citation to another document's version.
                            citation_refs += 1
                            continue
                        if ANOTHER_DOCUMENT.search(cell[: cell.find(phrase)]):
                            continue
                        copy_refs += 1
                        copy_rows.add((str(path.relative_to(ROOT)), version))
                        copy_docs.add(str(path.relative_to(ROOT)))
                        status = document_status(path)
                        copy_status.setdefault(status, set()).add(
                            str(path.relative_to(ROOT))
                        )
                        if decorated:
                            decorated_copies += 1
                            decorated_documents.add(str(path.relative_to(ROOT)))
                    # The plural form is this class too, and it is counted
                    # apart, because the corpus holds it in a different shape.
                    for referenced, phrase in references_by_form(cell)["plural"]:
                        if referenced == version or referenced not in versions:
                            continue
                        if ANOTHER_DOCUMENT.search(cell[: cell.find(phrase)]):
                            continue
                        plural_copies += 1
                        plural_documents.add(str(path.relative_to(ROOT)))
                    # The population the singular rule finds, at each width of
                    # the binding. The width at which it stops growing is the
                    # rule's reach, and it is measured rather than asserted.
                    # The same filters the copy class applies are applied here,
                    # so the numbers are comparable with it.
                    for width, pattern in NAMES_ROW_BY_WIDTH.items():
                        for match in pattern.finditer(cell):
                            named = match.group("v1") or match.group("v2")
                            if named is None:
                                continue
                            named = normalise_key(named)
                            if named == version or named not in versions:
                                continue
                            if redirect_binding(match, cell)[0]:
                                continue
                            phrase = match.group(0)
                            if ANOTHER_DOCUMENT.search(cell[: cell.find(phrase)]):
                                continue
                            saturation[width] += 1
                    for match in NAMES_TEXT.finditer(cell):
                        history_refs += 1
                        history_docs.add(str(path.relative_to(ROOT)))
                        history_rows_seen.add((str(path.relative_to(ROOT)), version))
                    for match in NAMES_ROW.finditer(cell):
                        referenced = match.group("v1") or match.group("v2")
                        if referenced is None:
                            continue
                        referenced = normalise_key(referenced)
                        if referenced == version or referenced not in versions:
                            continue
                        binding, side = redirect_binding(match, cell)
                        if not binding:
                            continue
                        phrase = match.group(0)
                        if ANOTHER_DOCUMENT.search(cell[: cell.find(phrase)]):
                            # The gate drops an attribution to another
                            # document before it decides anything, so the
                            # count drops it too: a measurement that applied
                            # one filter fewer than the gate would report a
                            # population the gate never excludes.
                            continue
                        # A version that names a row of ANOTHER table: history,
                        # not a copy. It is excluded, and it is counted, so the
                        # exclusion is a number the tool produces. The count
                        # uses the SAME rule the gate uses, so it cannot report
                        # a population the gate does not exclude.
                        redirect_refs += 1
                        redirect_rows.add((str(path.relative_to(ROOT)), version))
                        redirect_docs.add(str(path.relative_to(ROOT)))
                        redirect_kinds[side] += 1

    print(f"documents scanned: {len(paths)}")
    print(f"version-history rows scanned: {rows_scanned}")
    print(f"documents carrying a version-history table: {len(tables)}")
    print(f"rows carrying four cells or more: {wide_rows}")
    print(f"  of those, with a non-empty last cell: {wide_last_nonempty}")
    print(f"  of those, whose third cell is empty: {wide_third_empty}")
    print(
        "  of those, whose third cell repeats the last cell: "
        f"{wide_third_equals_last}"
    )
    print(
        "  of those, whose last cell is one of the row's longest cells: "
        f"{wide_last_longest}"
    )
    print(
        "  of those, whose third cell is one of the row's longest cells: "
        f"{wide_third_longest}"
    )
    print(f"copy-class references: {copy_refs}")
    print(f"copy-class rows: {len(copy_rows)}")
    print(f"copy-class documents: {len(copy_docs)}")
    print(
        "  of those, sitting in a row whose key is not a plain version "
        f"(decorated): {decorated_copies} in {len(decorated_documents)} "
        "document(s)"
    )
    print(
        "  of those, made in the plural form (a list of two or more siblings): "
        f"{plural_copies} in {len(plural_documents)} document(s)"
    )
    print(
        f"references a row makes to itself: {self_refs} in {len(self_rows)} "
        f"row(s) of {len(self_documents)} document(s)"
    )
    print("  copy-class documents by status: " + ", ".join(
        f"{len(docs)} {status}" for status, docs in sorted(copy_status.items())
    ))
    print(f"rows carrying three cells: {three_cell_rows}")
    print(f"  of those, holding an escaped pipe: {three_cell_escaped}")
    print(
        "references to a published revision's text, wording or section "
        f"(history class): {history_refs} in {len(history_rows_seen)} row(s) of "
        f"{len(history_docs)} document(s)"
    )
    print(
        "references to a revision this table does not carry (citations): "
        f"{citation_refs}"
    )
    print(
        "references excluded because the phrase redirects the noun to another "
        "table (history, not a copy): "
        f"{redirect_refs} in {len(redirect_rows)} row(s) of "
        f"{len(redirect_docs)} document(s)"
    )
    print(
        "  of those, the redirect stands before the noun: "
        f"{redirect_kinds['before']}; after it: {redirect_kinds['after']}"
    )

    pairs = 0
    documents = 0
    largest = 0
    for _name, found in tables:
        touched = False
        for rows in found:
            token_lists = [(" ".join(cells)).split() for _version, cells in rows]
            for i in range(len(rows)):
                for j in range(i + 1, len(rows)):
                    run = longest_shared_run(token_lists[i], token_lists[j], 8)
                    if run >= 8:
                        pairs += 1
                        touched = True
                        if run > largest:
                            largest = run
        if touched:
            documents += 1
    print(f"row-pairs sharing eight or more consecutive words: {pairs}")
    print(f"documents holding such a pair: {documents}")
    print(f"largest shared run: {largest}")
    print(
        "documents whose frontmatter declares a version: "
        f"{frontmatter_documents}"
    )
    print(
        "  of those, whose declared version disagrees with their highest "
        f"version row: {frontmatter_disagree}"
    )
    print(
        "documents whose version-history table carries a row keyed by an "
        "integer with no dot, bare or v-prefixed: "
        f"{len(integer_key_documents)}"
    )
    print(
        "  of those, whose every row carries such a key: "
        f"{len(integer_key_only_documents)}"
    )
    print(
        "  of those, whose such key carries no 'v' at all: "
        f"{len(digit_key_documents)}"
    )
    print(
        "  the largest such key in the corpus: "
        f"{integer_key_max}, in {integer_key_max_document}, whose table "
        f"carries {integer_key_max_rows} row(s)"
    )
    print(
        "documents whose version-history table carries two rows with the same "
        f"key: {len(duplicate_row_documents)}"
    )
    print(
        "headings that name a version history or a changelog but are not in a "
        f"shape this lint reads: {unmatched_headings}"
    )
    print(
        "copy-class references the singular rule finds, by the number of words "
        "it may put between the version and the word 'row': "
        + ", ".join(f"{width} word(s): {saturation[width]}" for width in sorted(saturation))
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--strict", action="store_true", help="report everything and always fail"
    )
    parser.add_argument(
        "--write-baseline",
        action="store_true",
        help="rewrite the baseline from current findings",
    )
    parser.add_argument(
        "--measure",
        action="store_true",
        help="print the measurements this lint's docstring quotes, and exit",
    )
    parser.add_argument(
        "--root",
        help=(
            "treat this directory as the repository root, so the linter can be "
            "run against a fixture corpus. Defaults to the real root."
        ),
    )
    parser.add_argument(
        "--baseline",
        help="read and write this baseline file instead of the repository's",
    )
    args = parser.parse_args()

    global ROOT, RFC_ROOT, BASELINE_PATH
    if args.root:
        ROOT = Path(args.root).resolve()
        RFC_ROOT = ROOT / "rfcs"
    if args.baseline:
        BASELINE_PATH = Path(args.baseline)
    elif args.root:
        BASELINE_PATH = ROOT / "baseline.txt"

    if not RFC_ROOT.is_dir():
        # A missing corpus is a broken gate, not a clean one.
        print(f"no rfcs/ directory at {RFC_ROOT}", file=sys.stderr)
        return 2

    if args.measure:
        measure(sorted(RFC_ROOT.rglob("*.md")))
        return 0

    scanned = 0
    with_history = 0
    found: list[tuple[str, str, str, str]] = []
    for path in sorted(RFC_ROOT.rglob("*.md")):
        scanned += 1
        text = path.read_text(encoding="utf-8", errors="replace")
        if not VH_HEADING.search(text):
            continue
        with_history += 1
        found.extend(findings_for(path))

    current: dict[str, str] = {}
    for site, signature, _, _ in found:
        # One site can carry more than one reference. The signature records
        # every reference the row makes, so a row that gains a second
        # reference reads as new.
        current[site] = (
            current[site] + ";" + signature if site in current else signature
        )

    if args.write_baseline:
        write_baseline(BASELINE_PATH, current)
        print(f"baseline written: {len(current)} row(s) naming a sibling row")
        return 0

    baseline = read_baseline(BASELINE_PATH)
    new_sites = sorted(site for site, sig in current.items() if baseline.get(site) != sig)
    baselined = sorted(site for site, sig in current.items() if baseline.get(site) == sig)
    # A baseline entry is STALE when the row no longer names a sibling row at
    # all. A row that names a DIFFERENT sibling is not stale — it is changed,
    # and it is already reported as new, because its signature differs. Listing
    # it as stale as well called a live finding "fixed", and the same site
    # appeared in both lists.
    stale = sorted(site for site in baseline if site not in current)

    print(f"scanned: {scanned} RFC file(s); {with_history} carry a Version History")
    print(f"row(s) naming a sibling row: {len(current)}")
    print(f"baselined: {len(baselined)} of {len(current)} finding(s); "
          f"stale baseline entries: {len(stale)}")
    if stale:
        print("baselined findings now fixed — shrink with --write-baseline")
        for site in stale:
            print(f"  {site}")

    failed = False
    if new_sites:
        failed = True
        print("\nNEW row(s) naming a sibling row — not in baseline:")
        for site in new_sites:
            print(f"  {site}")
            print(f"      {current[site]}")
        print(
            "\nA version row states what changed in the document. A row that quotes\n"
            "another row of the same table is a copy of it: the row it names is\n"
            "rewritten when its revision is corrected, and the two then disagree.\n"
            "State the fact once, in the document's text, and let the row say what\n"
            "changed."
        )

    if failed:
        return 1

    if args.strict and current:
        return 1

    print("\nno new version rows naming a sibling row.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
