#!/usr/bin/env python3
"""Lint for a **parallel clock abstraction** outside the canonical home.

`crates/octo-time` is the canonical home for clock, epoch and finality. It
got there the hard way: the tree carried **three** hand-rolled wall-clock
traits (`octo-cap-macaroon`, `octo-protocol`, `octo-governance`) plus a
re-export path through `quota-router-storage`, so a reader asking "what is
a clock here" had to know which crate it happened to live in. Each of the
three shared the same single-method wall-clock shape (their names and
units differed) and each drifted independently.

A convention that was violated three times needs enforcement rather than
another paragraph in a module doc. This gate is that enforcement. It
reports three things, and all three are measured rather than asserted. Before they run, comments and literal contents are stripped from each file while keeping line count: line comments and nested block comments are removed, raw string literals (`r"..."`, `r#"..."#` and the `br`/`cr` forms) and ordinary string literals are blanked including multi-line bodies, and the contents of char literals are replaced by spaces while the quote characters of ordinary strings and char literals stay, so a brace, parenthesis or semicolon inside them is not counted as code and a lifetime such as `'a` stays intact.

1. **A trait that reads wall-clock time, declared outside `octo-time`.**
   Detected by shape, not by name: a trait (including `unsafe trait`)
   declaring a parameterless method (including `async`, `const` and
   `unsafe` methods, an optional same-line attribute and an optional
   balanced generic parameter list whose angles may nest and contain `->`
   bounds or const-generic brace expressions) taking a receiver of the form
   `self`, `mut self`, `&self`, `&mut self`, `&'a self` or `&'a mut self`
   (with an optional trailing comma), whose name reads as "the time now"
   and whose return type is `u64`, `i64`, `u32`, `i32` or `Option<u64>`.
   The method header is joined across lines through its first top-level
   `{` or `;`, so a wrapped generic list, receiver or return type is still
   matched, and a method header may start on the line that opens the trait
   body, whether that is the declaration line or a later line; every method
   header on that line is matched, not only the first. The trait body is
   tracked by brace depth from its declaration, so a `}` closing a
   default method body does not end the trait; a one-line trait
   declaration is not scanned and does not leave the trait open. Naming
   the trait `Clock` or `WallClock` or `TimeSource` all fail this gate; so
   does an unnamed one that reads the clock.

2. **A re-export of the canonical clock types from another crate.** A
   `pub use` statement (with any visibility restriction, such as
   `pub(crate) use`, and whether `pub` and `use` share a line or split
   across two) is joined across lines through its top-level `;`, so a
   multi-line re-export tree is matched. The trait is one trait either way,
   but a second import path is what made
   `quota_router_storage::Clock` and `octo_cap_macaroon::Clock` mean the
   same thing while looking like two.

3. **A named wall-clock helper that reads the OS clock itself.** A free
   function or impl method (including `async`, `const`, `unsafe` and
   `extern` functions whether or not an ABI string is written, an optional
   visibility qualifier such as `pub` or `pub(crate)`, an optional
   same-line attribute and an optional balanced generic parameter list
   whose angles may nest and contain `->` bounds or const-generic brace
   expressions) whose name matches the helper list (`now`, `now_*`,
   `*_now`, `*unix_now*`, `current_unix*`, `unix_millis`, `epoch_millis`,
   `now_ms`, `unix_secs_now`, `format_rfc3339_now`) and whose following
   lines up to the closing brace at the declaration's indentation or 39
   lines contain `SystemTime::now()`. The declaration head is scanned
   across lines to its first top-level `{` or `;` and the generic parameter
   list is removed from the joined head, so a wrapped generic list or
   receiver is still matched: a body-less declaration (ending in `;`, for
   example a trait method) has no following body to scan, and a head that
   reaches neither before the end of the file is treated as body-less. The
   declaration head is not searched; text after the opening brace on that
   line is body and is searched unless the body opens and closes on its
   opening line (a top-level `{` whose matching `}` is on the same line),
   which is not detected and does not spill into the next function. Lines
   inside a `#[cfg(test)] mod` block — whether the attribute
   is on its own line or on the `mod` line, and whether the opening brace is
   on the `mod` line or a later line — are skipped.

What is deliberately NOT reported:

- **A direct `SystemTime::now()` call outside a time-named helper.** That
  is a real and separate question — the tree has hundreds of them, some of
  which are legitimately not an abstraction concern (measuring an elapsed
  duration, seeding an RNG). Folding them into this gate would bury the
  parallel-abstraction signal under an unrelated backlog, and the two want
  different fixes.
- **Anything inside `crates/octo-time` or in a path with a `tests`
  component.** The canonical home declares the trait; that is what makes
  it the home. A `#[cfg(test)] mod` block is skipped only by Rule 3; Rules
  1 and 2 still scan it.

The baseline is EMPTY for all three rules, because the tree has been
cleaned: the gate is green today and fails on the first new parallel
clock. The 38 named helpers it found were folded onto the canonical clock
and the baseline was shrunk to nothing. A baseline entry may only shrink,
and a stale entry FAILS, so an entry cannot be left behind to silently
absorb a future finding.

Run: python3 scripts/lint-parallel-clock.py [--root ROOT] [--write-baseline]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE_PATH = Path(__file__).resolve().parent / "lint-parallel-clock-baseline.txt"

# The canonical home. Everything it declares is the point.
CANONICAL_CRATE = "octo-time"

# A method that reads as "what time is it now", taking a receiver of the
# form `self`, `mut self`, `&self`, `&mut self`, `&'a self` or
# `&'a mut self` and returning `u64`, `i64`, `u32`, `i32` or `Option<u64>`.
# The return type is what keeps this honest: a monotonic `Instant` or a
# `Duration` is a different question, and a wall clock in unix units is
# always an integer. The declaration may carry a generic parameter list,
# and its header may wrap across lines.
TIME_METHOD = re.compile(
    r"^\s*(?:#\[[^\]]*\]\s*)*(?:(?:async|unsafe|const)\s+)*fn\s+"
    r"(now|now_unix|now_unix_ms|now_unix_secs|unix_millis|unix_secs|unix_ms|"
    r"try_unix_millis|unix_nanos|current_unix\w*)"
    r"\s*\(\s*"
    r"(?:&\s*(?:'[A-Za-z_]\w*\s*)?)?(?:mut\s+)?self\s*,?\s*"
    r"\)\s*->\s*(?:(?:u64|i64|u32|i32)\b|Option\s*<\s*u64\s*>)"
)

# The start of any method declaration inside a trait body. The full
# signature is joined across lines and its generic parameter list is
# removed before TIME_METHOD is applied, so a method whose generics,
# receiver or return type wrap onto another line is matched.
FN_START = re.compile(r"^\s*(?:#\[[^\]]*\]\s*)*(?:(?:async|unsafe|const)\s+)*fn\s+\w+")

TRAIT_DECL = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?trait\s+(\w+)"
)

# Rule 3. A free function or impl method whose NAME says it answers
# "what time is it" and whose BODY reads the operating system clock.
#
# This is the lesser form of the same defect, and it is why a survey was run
# before deciding to gate it: the tree has 269 direct `SystemTime::now()`
# calls, and they are not one population. Most are inline reads in adapters,
# rate limiters and storage rows, some measure an elapsed duration, some seed
# an RNG, 32 are in test files and 24 are comments. A gate over all of them
# would either over-report or need an exemption list longer than the rule.
#
# What IS the same defect as a parallel trait is a NAMED helper: a function
# called `now_unix`, `epoch_millis` or `unix_secs_now` that reads the clock
# itself. That is a second place a caller can ask what time it is, and it
# drifts the same way the three traits did. The name is what makes it a
# finding — an inline read has no name to answer to, a helper does.
#
# A helper that DELEGATES to the canonical clock is not a finding: it reads
# the operating system in exactly one place, which is the whole point. That
# is how `octo-whatsapp`'s helpers were fixed.
HELPER_FN = re.compile(
    r"^\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\s*\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?"
    r"(?:unsafe\s+)?(?:extern\s+(?:\"[^\"]*\"\s+)?)?fn\s+"
    r"((?:now|now_\w+|\w+_now|\w*unix_now\w*|current_unix\w*|unix_millis|"
    r"epoch_millis|now_ms|unix_secs_now|format_rfc3339_now))"
    r"\s*\("
)
OS_CLOCK = re.compile(r"SystemTime::now\(\)")

# The canonical clock's type names, re-exported from somewhere that is not
# the canonical crate.
CLOCK_TYPES = r"(?:WallClock|SystemClock|FixedClock|ManualClock|Clock)"
REEXPORT = re.compile(
    r"^\s*pub(?:\s*\([^)]*\))?\s+use\s+([^;]*\b" + CLOCK_TYPES + r"\b[^;]*);"
)
CANONICAL_SOURCE = re.compile(r"\bocto_time\b")


def _code_lines(lines: list[str]) -> list[str]:
    """Strip comments and literal contents from `lines`, keeping one per line.

    A line comment is removed, block comments are removed (including nested
    ones), raw string literals (`r"..."`, `r#"..."#` and the `br`/`cr` forms)
    and ordinary string literals are blanked (including multi-line bodies),
    and the contents of char literals are replaced by spaces while the quote
    characters of ordinary strings and char literals stay, so braces,
    parentheses and semicolons inside them are not counted as code. A
    lifetime (`'a`) is left intact.
    """
    result: list[str] = []
    comment_depth = 0
    in_string = False
    raw_hashes = -1
    for line in lines:
        out: list[str] = []
        i = 0
        n = len(line)
        while i < n:
            if raw_hashes >= 0:
                if line[i] == '"' and line.startswith("#" * raw_hashes, i + 1):
                    out.append('"' + "#" * raw_hashes)
                    i += 1 + raw_hashes
                    raw_hashes = -1
                    continue
                out.append(" ")
                i += 1
                continue
            if in_string:
                if line[i] == "\\" and i + 1 < n:
                    out.append("  ")
                    i += 2
                    continue
                if line[i] == '"':
                    out.append('"')
                    i += 1
                    in_string = False
                    continue
                out.append(" ")
                i += 1
                continue
            if comment_depth:
                if line.startswith("/*", i):
                    comment_depth += 1
                    i += 2
                elif line.startswith("*/", i):
                    comment_depth -= 1
                    i += 2
                else:
                    i += 1
                continue
            if line.startswith("//", i):
                break
            if line.startswith("/*", i):
                comment_depth = 1
                i += 2
                continue
            ch = line[i]
            if ch == '"':
                out.append('"')
                i += 1
                in_string = True
                continue
            raw_start = _RAW_START.match(line, i)
            if raw_start and (
                i == 0 or not (line[i - 1].isalnum() or line[i - 1] == "_")
            ):
                raw_hashes = len(raw_start.group(1))
                out.append(" " * (raw_start.end() - i))
                i = raw_start.end()
                continue
            if ch == "'":
                if i + 2 < n and line[i + 1] != "\\" and line[i + 2] == "'":
                    out.append("' '")
                    i += 3
                    continue
                if i + 1 < n and line[i + 1] == "\\":
                    # The character after the backslash is escaped, so a
                    # closing quote starts no earlier than `i + 3`; an
                    # escaped quote (`'\''`) is content, not the closer.
                    # Scan to the closing quote with no length cap: a valid
                    # escape such as `\u{1_0_F_F_F_F}` has no fixed width.
                    j = i + 3
                    while j < n:
                        if line[j] == "'":
                            out.append("' '")
                            i = j + 1
                            break
                        j += 1
                    else:
                        out.append("'")
                        i += 1
                    continue
                # A lifetime such as `'a`: the quote is kept and the name is
                # scanned as ordinary code.
                out.append("'")
                i += 1
                continue
            out.append(ch)
            i += 1
        result.append("".join(out))
    return result


_RAW_START = re.compile(r'(?:br|cr|r)(#*)"')


def _top_level_targets(code: str, targets: str) -> list[int]:
    """Return indices of target chars at paren, bracket and angle depth zero.

    Parentheses and brackets are tracked directly. Angle brackets and their
    closures are tracked only at paren/bracket depth zero; `<<` at angle zero
    is a shift and not two generic openers, and `->` is not a closing angle.
    A brace inside an angle list (a const-generic argument such as
    `Foo<{ 1 }>`) is skipped as a balanced expression, so it is neither a
    target nor an angle closer.
    """
    found: list[int] = []
    depth = 0
    angle = 0
    const_depth = 0
    i = 0
    n = len(code)
    while i < n:
        ch = code[i]
        if const_depth > 0:
            if ch == "{":
                const_depth += 1
            elif ch == "}":
                const_depth -= 1
            i += 1
            continue
        if depth == 0 and ch == "<":
            if angle == 0 and code.startswith("<<", i):
                i += 2
                continue
            angle += 1
            i += 1
            continue
        if depth == 0 and ch == ">":
            if i > 0 and code[i - 1] == "-":
                i += 1
                continue
            if angle > 0:
                angle -= 1
            i += 1
            continue
        if ch in "([":
            depth += 1
            i += 1
            continue
        if ch in ")]":
            depth = max(0, depth - 1)
            i += 1
            continue
        if ch == "{" and depth == 0 and angle > 0:
            const_depth = 1
            i += 1
            continue
        if depth == 0 and angle == 0 and ch in targets:
            found.append(i)
        i += 1
    return found


def _top_level_brace(code: str) -> bool:
    """True when `code` has a top-level `{`."""
    return bool(_top_level_targets(code, "{"))


def _one_line_body(code: str) -> bool:
    """True when a top-level `{` on `code` closes on that same line."""
    opens = _top_level_targets(code, "{")
    if not opens:
        return False
    body_depth = 1
    for ch in code[opens[0] + 1 :]:
        if ch == "{":
            body_depth += 1
        elif ch == "}":
            body_depth -= 1
            if body_depth == 0:
                return True
    return False


def _declaration_kind(code_lines: list[str], index: int) -> str:
    """Return 'body' at a first top-level `{`, 'none' at a first top-level `;`.

    The declaration head is scanned across lines to its first top-level `{`
    or `;`, with parentheses, brackets, angles and const-generic braces
    tracked so a `;` inside an array type such as `[u8; 16]` does not look
    like the end of a body-less declaration and a `{` inside a const-generic
    argument such as `Foo<{ 1 }>` does not look like a body. Lines have
    already had comments and literal contents removed. A head that reaches
    neither before the end of the file is treated as body-less.
    """
    _, _, terminator = _header_span(code_lines, index)
    return "body" if terminator == "{" else "none"


def _signature_text(first: str, rest: list[str]) -> str:
    """Join a fn header from `first` and following lines to its first `{` or `;`."""
    text = " ".join([first.strip()] + [line.strip() for line in rest if line.strip()])
    hits = _top_level_targets(text, "{;")
    if hits:
        return text[: hits[0] + 1]
    return text


def _signature(code_lines: list[str], start: int) -> str:
    """Join a fn header across lines up to its first top-level `{` or `;`."""
    return _signature_text(code_lines[start], code_lines[start + 1 :])


def _header_span(code_lines: list[str], start: int) -> tuple[str, int, str]:
    """Return a joined fn header, the line of its first top-level `{` or `;`,
    and that terminator character (empty when the head reaches no terminator).

    The header starts at `start` and is joined across lines through the first
    top-level `{` or `;`, so a declaration whose generic parameter list or
    receiver wraps is matched from line `start`.
    """
    parts: list[str] = []
    for index in range(start, len(code_lines)):
        parts.append(code_lines[index].strip())
        text = " ".join(part for part in parts if part)
        hits = _top_level_targets(text, "{;")
        if hits:
            return text[: hits[0] + 1], index, text[hits[0]]
    return " ".join(part for part in parts if part), len(code_lines) - 1, ""


_FN_HEAD = re.compile(
    r"^\s*(?:#\[[^\]]*\]\s*)*"
    r"(?:pub(?:\s*\([^)]*\))?\s+)?"
    r"(?:(?:async|unsafe|const)\s+)*"
    r"(?:extern\s+(?:\"[^\"]*\"\s+)?)?"
    r"fn\s+\w+\s*"
)


def _drop_generics(text: str) -> str:
    """Remove a balanced generic parameter list after a fn name.

    The declaration head may carry visibility and `extern` qualifiers, so a
    `pub fn now<T>(&self)` becomes `pub fn now(&self)` before the guards
    match. Angles are balanced, `->` inside a bound is not a closing angle,
    and a brace expression inside a bound (a const-generic argument) is
    skipped, so `fn now<F: Fn() -> u64>(&self)` becomes `fn now(&self)`.
    """
    match = _FN_HEAD.match(text)
    if not match:
        return text
    i = match.end()
    if i >= len(text) or text[i] != "<":
        return text
    depth = 0
    j = i
    n = len(text)
    while j < n:
        ch = text[j]
        if ch == "{":
            brace = 1
            j += 1
            while j < n and brace > 0:
                if text[j] == "{":
                    brace += 1
                elif text[j] == "}":
                    brace -= 1
                j += 1
            continue
        if ch == "-" and j + 1 < n and text[j + 1] == ">":
            j += 2
            continue
        if ch == "<":
            depth += 1
        elif ch == ">":
            depth -= 1
            if depth == 0:
                j += 1
                break
        j += 1
    if depth == 0 and j > i:
        return text[: match.end()] + text[j:]
    return text


def _trait_clock_method(text: str, rest: list[str]) -> bool:
    """True when a trait body fragment contains a top-level wall-clock method.

    Every `fn` at brace, paren and bracket depth zero is considered, so a
    second method header after the first on the same line is still matched.
    """
    for match in re.finditer(r"\bfn\s+\w+", text):
        pos = match.start()
        prefix = text[:pos]
        if prefix.count("{") - prefix.count("}") > 0:
            continue
        if prefix.count("(") - prefix.count(")") > 0:
            continue
        if prefix.count("[") - prefix.count("]") > 0:
            continue
        signature = _signature_text(text[pos:], rest)
        if TIME_METHOD.match(_drop_generics(signature)):
            return True
    return False


def _mod_body_line(code_lines: list[str], mod_line: int) -> int | None:
    """Return the line holding a `mod` item's opening brace, or None.

    The brace may be on the `mod` line or on a later line (an Allman-style
    `mod tests` followed by `{`). A `mod` item ending in `;` has no body.
    """
    if "{" in code_lines[mod_line]:
        return mod_line
    if ";" in code_lines[mod_line]:
        return None
    for follow in range(mod_line + 1, min(mod_line + 4, len(code_lines))):
        statement = code_lines[follow].strip()
        if not statement:
            continue
        if statement.startswith("{"):
            return follow
        if ";" in statement:
            return None
    return None


def _is_pub_use_start(code_lines: list[str], index: int) -> bool:
    """True when a `pub use` statement starts at `index`.

    `pub` or `pub(...)` may share a line with `use` or sit on the line
    before it.
    """
    if re.match(r"^\s*pub(?:\s*\([^)]*\))?\s+use\b", code_lines[index]):
        return True
    if re.match(r"^\s*pub(?:\s*\([^)]*\))?\s*$", code_lines[index]):
        for follow in range(index + 1, min(index + 3, len(code_lines))):
            statement = code_lines[follow].strip()
            if not statement:
                continue
            return statement.startswith("use ")
    return False


def _use_statement(code_lines: list[str], start: int) -> tuple[str, int]:
    """Join a `pub use` statement across lines through its top-level `;`."""
    parts: list[str] = []
    depth = 0
    for index in range(start, len(code_lines)):
        code = code_lines[index]
        segment: list[str] = []
        for ch in code:
            if ch in "({[":
                depth += 1
            elif ch in ")}]":
                depth = max(0, depth - 1)
            segment.append(ch)
            if depth == 0 and ch == ";":
                parts.append("".join(segment).strip())
                return " ".join(part for part in parts if part), index
        parts.append("".join(segment).strip())
    return " ".join(part for part in parts if part), len(code_lines) - 1


def scan(root: Path) -> list[str]:
    """Return one `path:line: reason` string per finding, sorted."""
    findings: list[str] = []
    crates = root / "crates"
    if not crates.is_dir():
        return findings

    for path in sorted(crates.rglob("*.rs")):
        try:
            relative = path.relative_to(root)
        except ValueError:  # pragma: no cover - defensive
            continue
        parts = relative.parts
        if len(parts) > 1 and parts[1] == CANONICAL_CRATE:
            continue
        # An integration-test file is a fixture, not a substrate.
        if "tests" in parts:
            continue

        text = path.read_text(encoding="utf-8", errors="replace")
        raw_lines = text.split("\n")
        lines = _code_lines(raw_lines)

        # Rule 1: a trait that reads wall-clock time. The trait body is
        # tracked by brace depth, so a `}` that closes a default method body
        # does not end the trait.
        open_trait: tuple[str, int] | None = None
        trait_depth = 0
        trait_started = False
        for index, code in enumerate(lines):
            declaration = TRAIT_DECL.match(code)
            if declaration:
                delta = code.count("{") - code.count("}")
                if _top_level_brace(code) and delta <= 0:
                    # A one-line trait declaration is not scanned, and it
                    # must not leave a trait open for later lines.
                    open_trait = None
                    trait_started = False
                    continue
                open_trait = (declaration.group(1), index + 1)
                trait_depth = max(delta, 0)
                trait_started = delta > 0
                if trait_started:
                    brace_index = _top_level_targets(code, "{")[0]
                    remainder = code[brace_index + 1 :]
                    if _trait_clock_method(remainder, lines[index + 1 :]):
                        findings.append(
                            f"{relative}:{index + 1}: trait "
                            f"`{declaration.group(1)}` declares a wall-clock "
                            f"method outside {CANONICAL_CRATE}"
                        )
                        open_trait = None
                continue
            if open_trait is None:
                continue
            name, at = open_trait
            if not trait_started:
                if _top_level_brace(code):
                    delta = code.count("{") - code.count("}")
                    brace_index = _top_level_targets(code, "{")[0]
                    remainder = code[brace_index + 1 :]
                    if _trait_clock_method(remainder, lines[index + 1 :]):
                        findings.append(
                            f"{relative}:{at}: trait `{name}` declares a "
                            f"wall-clock method outside {CANONICAL_CRATE}"
                        )
                        open_trait = None
                        continue
                    trait_started = delta > 0
                    trait_depth = max(delta, 0)
                    if trait_depth <= 0:
                        open_trait = None
                elif ";" in code:
                    # A trait declaration without a body.
                    open_trait = None
                continue
            if FN_START.match(code):
                if _trait_clock_method(code, lines[index + 1 :]):
                    findings.append(
                        f"{relative}:{at}: trait `{name}` declares a wall-clock "
                        f"method outside {CANONICAL_CRATE}"
                    )
                    # One finding per trait is enough; the reader does not need
                    # the same trait reported once per method.
                    open_trait = None
                    continue
            trait_depth += code.count("{") - code.count("}")
            if trait_depth <= 0:
                open_trait = None

        # Rule 3: a named wall-clock helper that reads the OS clock itself.
        # Test scope is excluded: a test that reads the clock is a fixture, not
        # a second answer to "what time is it" that a caller can depend on.
        test_lines: set[int] = set()
        for index, code in enumerate(lines):
            stripped = code.strip()
            if not stripped.startswith("#[cfg(test)]"):
                continue
            after = stripped[len("#[cfg(test)]") :].strip()
            mod_line: int | None = None
            if "mod " in after:
                mod_line = index
            else:
                for follow in range(index + 1, min(index + 4, len(lines))):
                    if "mod " in lines[follow]:
                        mod_line = follow
                        break
            if mod_line is None:
                continue
            open_line = _mod_body_line(lines, mod_line)
            if open_line is None:
                continue
            indent = len(lines[mod_line]) - len(lines[mod_line].lstrip())
            for close in range(open_line + 1, len(lines)):
                if lines[close].strip() == "}" and (
                    len(lines[close]) - len(lines[close].lstrip())
                ) == indent:
                    test_lines.update(range(mod_line, close + 1))
                    break

        for index, code in enumerate(lines):
            if index in test_lines:
                continue
            if not _FN_HEAD.match(code):
                # Only a function declaration line can start a helper head;
                # joining every line would let an unbalanced comparison `<`
                # in ordinary code run the joined text to the end of file.
                continue
            signature, head_end, terminator = _header_span(lines, index)
            if terminator != "{":
                # A body-less declaration (for example a trait method ending
                # in `;`, or a head that reaches no terminator) has no
                # following body to scan.
                continue
            match = HELPER_FN.match(_drop_generics(signature))
            if not match:
                continue
            if _one_line_body(lines[head_end]):
                # A one-line body closes on its opening line: it is not
                # searched and the scan must not spill into the following
                # lines.
                continue
            indent = len(code) - len(code.lstrip())
            body: list[str] = []
            opens = _top_level_targets(lines[head_end], "{")
            if opens:
                # Body text after the opening brace on that line is part of
                # the body, not the declaration head.
                body.append(lines[head_end][opens[0] + 1 :])
            for follow in lines[head_end + 1 : head_end + 40]:
                stripped = follow.strip()
                if stripped == "}" and (len(follow) - len(follow.lstrip())) == indent:
                    break
                body.append(follow)
            if any(OS_CLOCK.search(b) for b in body):
                findings.append(
                    f"{relative}:{index + 1}: fn `{match.group(1)}` is a named "
                    f"wall-clock helper that reads the OS clock outside "
                    f"{CANONICAL_CRATE}"
                )

        # Rule 2: a second import path for the canonical clock. A `pub use`
        # statement is joined across lines through its top-level `;`, so a
        # multi-line re-export tree is matched.
        index = 0
        while index < len(lines):
            if not _is_pub_use_start(lines, index):
                index += 1
                continue
            statement, end = _use_statement(lines, index)
            match = REEXPORT.match(statement)
            if match and not CANONICAL_SOURCE.search(match.group(1)):
                findings.append(
                    f"{relative}:{index + 1}: re-exports a clock type from "
                    f"outside {CANONICAL_CRATE}"
                )
            index = end + 1

    return sorted(findings)


def read_baseline(path: Path) -> set[str]:
    if not path.exists():
        return set()
    return {line for line in path.read_text(encoding="utf-8").split("\n") if line.strip()}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(ROOT), help="repository root to scan")
    parser.add_argument("--baseline", default=None, help="baseline file to read and write")
    parser.add_argument(
        "--write-baseline",
        action="store_true",
        help="rewrite the baseline from current findings",
    )
    args = parser.parse_args()

    root = Path(args.root).resolve()
    baseline_path = Path(args.baseline) if args.baseline else BASELINE_PATH

    findings = scan(root)
    found = set(findings)

    if args.write_baseline:
        baseline_path.write_text(
            "".join(f"{line}\n" for line in findings), encoding="utf-8"
        )
        print(f"baseline written: {len(findings)} finding(s) -> {baseline_path}")
        return 0

    baselined = read_baseline(baseline_path)
    new = sorted(found - baselined)
    stale = sorted(baselined - found)

    print(f"scanned:      {root / 'crates'}")
    print(f"finding(s):   {len(findings)}")
    print(f"baselined:    {len(found & baselined)} of {len(findings)} finding(s)")
    print(f"stale baseline entries: {len(stale)}")

    if new:
        print("\nNEW parallel clock abstraction(s):")
        for line in new:
            print(f"  {line}")
        print(
            "\nA clock abstraction outside "
            f"`crates/{CANONICAL_CRATE}` is a second answer to a question the\n"
            "tree already answers once. Use `octo_time::wall::WallClock`."
        )

    if stale:
        print("\nSTALE baseline entries (the finding is gone; shrink the baseline):")
        for line in stale:
            print(f"  {line}")

    if new or stale:
        return 1

    print("\nno parallel clock abstractions.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
