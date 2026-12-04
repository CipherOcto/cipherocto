#!/usr/bin/env python3
"""The sync allowlist lint (RFC-0977 Rule T6).

**What this checks.** A database file opened with the sync enabled replicates
**every row of every table in that file** to every peer in the mission — the
WAL is table-agnostic, and the table list a node subscribes to is a
subscription hint, not an enforcement boundary (RFC-0977 Rule T2). So the set
of tables that may live in a synced file is an **allowlist**, and this lint
fails the build when a table is added to a synced file's migration catalog
without being added to the allowlist.

**Why the allowlist is inverted.** It lists the tables **permitted** in a
synced file, rather than the tables that must not be there. An inverted list
needs no classification of columns, and it is implementable today: a table
that is not on the list is a finding, and a table that *is* on the list has
been thought about.

**A table may also be in a synced file and never replicated.** A per-node
table — a migration tracker is the first — is declared `NODE LOCAL` in its DDL,
and the substrate consumes a replicated entry naming it as permanently
inapplicable rather than applying it (RFC-0978 R30). Such a table is not on
the allowlist, because the allowlist is the set of tables that **replicate**.

**The lint used to be blind to DDL declared in Rust outside one crate**, and a
per-node tracker in the synced file walked straight through the gap: the
tracker is created by `octo_storage_core`'s `apply_pending` through
`with_tracker_table`, in a crate the lint did not read, and the lint passed
clean while a per-node table sat on the replication path. The crate list is now
the crates that can create a table in a synced file, `#[cfg(test)]` modules are
excluded, and a `CREATE TABLE` whose name is **not a literal** must declare
`NODE LOCAL` — otherwise the lint cannot tell which table it creates, and a
table it cannot name is a table nobody has thought about.

**The quota-router catalog is not on the list, and no table in it may be.**
It holds the `outbox` table, whose payload is typed to carry a bearer capsule
and a capability token, and the LiteLLM and SCIM personal-data tables.
Opening that file with the sync would replicate all of it (RFC-0977 Rule T2).

Usage:  python3 scripts/lint-sync-allowlist.py
Exit:   0 = clean, 1 = findings.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The migration catalogs in the tree, and the file each one belongs to.
#
# The key is the catalog's directory, relative to the repository root; the
# value is the **file** the catalog's tables live in. Two catalogs that share
# a file would be one file's tables, and the allowlist is per file.
CATALOGS: dict[str, str] = {
    "crates/octo-ident-storage/migrations": "the registry file",
    "crates/quota-router-storage/migrations": "the quota-router catalog file",
    "crates/quota-router-sm-engine/migrations": "the quota-router state-machine file",
    "crates/octo-reputation/migrations": "the reputation file",
    "crates/octo-vault/migrations": "the vault file",
}

# The **allowlist**: the tables permitted in a file opened with the sync.
#
# The registry's file is the only synced file, and it holds exactly two
# tables. Every other catalog in the tree is local, and nothing in it may
# ever be added here: a table on this list is a table that will be replicated
# to every peer in the mission.
SYNCED_FILES: dict[str, set[str]] = {
    "the registry file": {"holder_registry", "revocation_events"},
}

# A `CREATE TABLE` statement, with or without `IF NOT EXISTS`. The table name
# may be quoted.
#
# The negative lookahead matters: without it the optional `IF NOT EXISTS`
# group simply fails to match and the pattern backtracks to reading `IF` as
# the table's name, so a `format!`-composed statement whose name is a variable
# would be reported as a table called `IF`.
_CREATE_NAME = (
    r"CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[\"`\[]?(?!IF\b)([A-Za-z_][A-Za-z0-9_]*)"
)

CREATE_TABLE = re.compile(r"^\s*" + _CREATE_NAME, re.IGNORECASE | re.MULTILINE)

# Where a `CREATE TABLE` appears at all, anywhere in a line. The name is
# captured separately, because a Rust `format!` composes the name from a
# variable and the literal-name pattern cannot match it.
CREATE_TABLE_ANYWHERE = re.compile(r"CREATE\s+TABLE", re.IGNORECASE)

# The name a `CREATE TABLE` creates, when it is a literal.
LITERAL_NAME = re.compile(_CREATE_NAME, re.IGNORECASE)

# The `NODE LOCAL` clause: the table's rows are this node's own and are never
# replicated (RFC-0978 R30).
NODE_LOCAL = re.compile(r"\bNODE\s+LOCAL\b", re.IGNORECASE)

# How much of the source after a `CREATE TABLE` is read as that statement. A
# table's columns and its trailing clause fit well inside this.
STATEMENT_WINDOW = 400

# A `#[cfg(test)]` module, whose DDL is a fixture and never reaches a file.
CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")


# The crates whose **Rust** source can declare a table's DDL in a synced file.
# A catalog is not the only place a table can be created: the audit chain's
# table is declared in `crates/octo-audit/src/storage/stoolap.rs`, and the
# migration tracker is created by `octo_storage_core`'s `apply_pending`
# through `with_tracker_table`. The list used to name only `octo-audit`, and
# the tracker walked straight through the gap — a per-node table on the
# replication path, and a lint that passed clean.
RUST_DDL_CRATES = (
    "crates/octo-audit",
    "crates/octo-ident-storage",
    "crates/octo-storage-core",
)


def scan_masks(text: str) -> tuple[bytearray, bytearray]:
    """Which characters of `text` are inside a string literal, and which are
    inside a comment.

    A table's DDL lives in a **string literal**; prose about a table lives in a
    comment. Reading the prose as DDL would report a doc comment as a table
    nobody has thought about, so the two are told apart before anything is
    matched.
    """
    length = len(text)
    in_string = bytearray(length)
    in_comment = bytearray(length)
    index = 0
    while index < length:
        char = text[index]
        if char == "/" and index + 1 < length and text[index + 1] == "/":
            end = text.find("\n", index)
            end = length if end == -1 else end
            for at in range(index, end):
                in_comment[at] = 1
            index = end
            continue
        if char == "/" and index + 1 < length and text[index + 1] == "*":
            depth = 1
            end = index + 2
            while end < length and depth:
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1
            for at in range(index, min(end, length)):
                in_comment[at] = 1
            index = end
            continue
        # A raw string: r"..." or r#"..."#
        if char == "r" and index + 1 < length and text[index + 1] in ('"', "#"):
            cursor = index + 1
            hashes = 0
            while cursor < length and text[cursor] == "#":
                hashes += 1
                cursor += 1
            if cursor < length and text[cursor] == '"':
                terminator = '"' + "#" * hashes
                found = text.find(terminator, cursor + 1)
                end = length if found == -1 else found + len(terminator)
                for at in range(index, end):
                    in_string[at] = 1
                index = end
                continue
        if char == '"':
            end = index + 1
            while end < length:
                if text[end] == "\\":
                    end += 2
                    continue
                if text[end] == '"':
                    end += 1
                    break
                end += 1
            for at in range(index, min(end, length)):
                in_string[at] = 1
            index = end
            continue
        if char == "'":
            # A char literal is a string; a lifetime is not.
            if index + 2 < length and text[index + 1] == "\\":
                end = index + 2
                while end < length and text[end] != "'":
                    end += 1
                end += 1
                for at in range(index, min(end, length)):
                    in_string[at] = 1
                index = end
                continue
            if index + 2 < length and text[index + 2] == "'":
                for at in range(index, index + 3):
                    in_string[at] = 1
                index += 3
                continue
            index += 1
            continue
        index += 1
    return in_string, in_comment


def test_module_ranges(text: str, in_string: bytearray, in_comment: bytearray) -> list[tuple[int, int]]:
    """The character ranges of every `#[cfg(test)] mod ... { ... }` block.

    A test's DDL creates a table in a throwaway database, and reading it as
    production DDL would bury the real findings under fixture noise. The block
    is found by brace matching, and braces inside string literals and comments
    are ignored.
    """
    ranges: list[tuple[int, int]] = []
    for match in CFG_TEST.finditer(text):
        if in_comment[match.start()] or in_string[match.start()]:
            continue
        brace = text.find("{", match.end())
        if brace == -1:
            continue
        depth = 0
        index = brace
        while index < len(text):
            if not in_string[index] and not in_comment[index]:
                if text[index] == "{":
                    depth += 1
                elif text[index] == "}":
                    depth -= 1
                    if depth == 0:
                        break
            index += 1
        ranges.append((match.start(), min(index + 1, len(text))))
    return ranges


def production_ddl_sites(text: str) -> list[int]:
    """The offsets of every `CREATE TABLE` that is real, production DDL.

    Real means: inside a string literal, and outside a `#[cfg(test)]` module.
    """
    in_string, in_comment = scan_masks(text)
    excluded = test_module_ranges(text, in_string, in_comment)
    sites: list[int] = []
    for match in CREATE_TABLE_ANYWHERE.finditer(text):
        start = match.start()
        if not in_string[start] or in_comment[start]:
            continue
        if any(begin <= start < end for begin, end in excluded):
            continue
        sites.append(start)
    return sites


def source_of(crate: str, source: Path) -> str:
    """The path a finding names, relative to the repository root."""
    return str(source.relative_to(ROOT))


def rust_sources(crate: str) -> list[Path]:
    """The production Rust sources of a crate.

    A crate's `tests/` and `benches/` directories are separate test crates:
    their DDL creates a table in a throwaway database, and reading it as
    production DDL would bury the real findings under fixture noise.
    """
    crate_dir = ROOT / crate
    if not crate_dir.is_dir():
        return []
    return [
        source
        for source in sorted(crate_dir.rglob("*.rs"))
        if "tests" not in source.relative_to(crate_dir).parts
        and "benches" not in source.relative_to(crate_dir).parts
    ]


def rust_declared_tables() -> dict[str, list[str]]:
    """Tables declared by a literal `CREATE TABLE` in Rust source, per crate."""
    out: dict[str, list[str]] = {}
    for crate in RUST_DDL_CRATES:
        for source in rust_sources(crate):
            text = source.read_text(encoding="utf-8", errors="replace")
            for start in production_ddl_sites(text):
                window = text[start : start + STATEMENT_WINDOW]
                named = LITERAL_NAME.search(window)
                if named:
                    out.setdefault(named.group(1), []).append(source_of(crate, source))
    return out


def rust_unnamed_tables() -> list[tuple[str, bool]]:
    """`CREATE TABLE` statements in Rust whose name is **not a literal**.

    Each is reported with whether it declares `NODE LOCAL`. A statement the
    lint cannot name is a table nobody has thought about, so it must say it is
    not replicated — otherwise it is a finding.
    """
    out: list[tuple[str, bool]] = []
    for crate in RUST_DDL_CRATES:
        for source in rust_sources(crate):
            text = source.read_text(encoding="utf-8", errors="replace")
            for start in production_ddl_sites(text):
                window = text[start : start + STATEMENT_WINDOW]
                if LITERAL_NAME.search(window):
                    continue
                out.append(
                    (source_of(crate, source), bool(NODE_LOCAL.search(window)))
                )
    return out


def rust_node_local_tables() -> dict[str, list[str]]:
    """Literal-named Rust tables that declare `NODE LOCAL`."""
    out: dict[str, list[str]] = {}
    for crate in RUST_DDL_CRATES:
        for source in rust_sources(crate):
            text = source.read_text(encoding="utf-8", errors="replace")
            for start in production_ddl_sites(text):
                window = text[start : start + STATEMENT_WINDOW]
                named = LITERAL_NAME.search(window)
                if named and NODE_LOCAL.search(window):
                    out.setdefault(named.group(1), []).append(source_of(crate, source))
    return out


def tables_in(catalog: Path) -> set[str]:
    """Every table a catalog's migrations create."""
    tables: set[str] = set()
    for sql_file in sorted(catalog.glob("*.sql")):
        text = sql_file.read_text(encoding="utf-8", errors="replace")
        tables.update(CREATE_TABLE.findall(text))
    return tables


def findings() -> list[str]:
    out: list[str] = []
    for rel, file_name in sorted(CATALOGS.items()):
        catalog = ROOT / rel
        if not catalog.is_dir():
            out.append(f"{rel}: the catalog directory does not exist")
            continue
        allowed = SYNCED_FILES.get(file_name)
        if allowed is None:
            # A local file: every table in it is fine, and none of them may
            # be on a synced file's allowlist.
            continue
        present = tables_in(catalog)
        for table in sorted(present):
            if table not in allowed:
                out.append(
                    f"{rel}: the table `{table}` is in a synced file "
                    f"({file_name}) and is not on the sync allowlist. "
                    f"A synced file replicates every row of every table in it."
                )
        # And the other way round: an allowlisted table must live in the
        # synced file it is allowlisted for. A table allowlisted for the
        # registry's file that actually lives in the quota-router catalog
        # would put a bearer capsule on the replication path.
        for table in sorted(allowed - present):
            out.append(
                f"the sync allowlist permits `{table}` in {file_name}, but "
                f"{rel} does not create it. If it lives in another file, that "
                f"file would be replicating it."
            )
    # A table allowlisted for a synced file must not also be created
    # somewhere else — in particular not by a `CREATE TABLE` in Rust, which
    # is where the audit chain's table lives.
    rust_tables = rust_declared_tables()
    for file_name, allowed in sorted(SYNCED_FILES.items()):
        for table in sorted(allowed):
            for source in rust_tables.get(table, []):
                out.append(
                    f"the sync allowlist permits `{table}` in {file_name}, but "
                    f"{source} creates it too. A table on the replication path "
                    f"must be created in exactly one place."
                )
    # A table on the allowlist **replicates**, so declaring it `NODE LOCAL` is
    # a contradiction: the allowlist would say it travels and the DDL would say
    # it does not.
    node_local = rust_node_local_tables()
    for file_name, allowed in sorted(SYNCED_FILES.items()):
        for table in sorted(allowed):
            for source in node_local.get(table, []):
                out.append(
                    f"the sync allowlist permits `{table}` in {file_name}, but "
                    f"{source} declares it NODE LOCAL. A table cannot both "
                    f"replicate and not replicate."
                )
    # A `CREATE TABLE` the lint cannot name is a table nobody has thought
    # about, so it must say it does not replicate. This is the rule that would
    # have caught the migration tracker: the tracker is created by a `format!`
    # whose name is a variable, in a crate the lint did not read, and a
    # per-node table sat on the replication path while the lint passed clean.
    for source, declares_node_local in rust_unnamed_tables():
        if not declares_node_local:
            out.append(
                f"{source}: a CREATE TABLE whose name is not a literal, and "
                f"which does not declare NODE LOCAL. The lint cannot tell "
                f"which table it creates, so it cannot check it against the "
                f"allowlist. Give it a literal name on the allowlist, or "
                f"declare it NODE LOCAL if it is per-node bookkeeping."
            )
    # A synced file that is not in the tree's catalog list is a finding: the
    # allowlist would name a file nobody opens.
    for file_name in sorted(SYNCED_FILES):
        if file_name not in CATALOGS.values():
            out.append(
                f"the sync allowlist names {file_name}, which is not a "
                f"migration catalog in the tree"
            )
    return out


def main() -> int:
    found = findings()
    if found:
        print("sync allowlist lint: findings\n", file=sys.stderr)
        for item in found:
            print(f"  - {item}", file=sys.stderr)
        print(
            "\nA table on the allowlist is replicated to every peer in the "
            "mission.\nSee RFC-0977 Rule T6.",
            file=sys.stderr,
        )
        return 1
    print("sync allowlist lint: clean")
    return 0


if __name__ == "__main__":
    sys.exit(main())
