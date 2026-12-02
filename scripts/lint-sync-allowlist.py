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
CREATE_TABLE = re.compile(
    r"^\s*CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[\"`\[]?([A-Za-z_][A-Za-z0-9_]*)",
    re.IGNORECASE | re.MULTILINE,
)


# The crates whose **Rust** source declares a table's DDL. A catalog is not
# the only place a table can be created: the audit chain's table is declared
# in `crates/octo-audit/src/storage/stoolap.rs`, not in a migration file, and
# a lint that only read the catalogs would not see it.
RUST_DDL_CRATES = (
    "crates/octo-audit",
)


def rust_declared_tables() -> dict[str, list[str]]:
    """Tables declared by a `CREATE TABLE` in Rust source, per crate."""
    out: dict[str, list[str]] = {}
    for crate in RUST_DDL_CRATES:
        crate_dir = ROOT / crate
        if not crate_dir.is_dir():
            continue
        for source in sorted(crate_dir.rglob("*.rs")):
            text = source.read_text(encoding="utf-8", errors="replace")
            for table in CREATE_TABLE.findall(text):
                out.setdefault(table, []).append(
                    f"{crate}/{source.relative_to(ROOT)}"
                )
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
