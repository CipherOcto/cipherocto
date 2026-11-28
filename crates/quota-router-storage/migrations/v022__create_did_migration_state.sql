-- RFC-0873 §Roles and Authorities — the Migrator row: "one-shot per
-- artifact; idempotent".
--
-- The migration of a DID-bearing artifact runs once. The state table
-- records that it ran, so a later open of the same artifact does not
-- pay for a full scan of the table the migration already rewrote.
--
-- The row is written in the SAME transaction as the rewrite (RFC-0873
-- §Data Migration Mechanism, item 4: the mapping is recorded with the
-- rewrite), so a state row exists if and only if the rewrite committed.
-- An aborted migration leaves no state row, and the artifact is
-- therefore retried on the next open — which is what "idempotent"
-- means for a migration that could not finish.
--
-- `rows_moved` is the number of rows the migration rewrote, and
-- `rows_total` is the number of rows the artifact held when the
-- migration finished. The total is the guard that makes the skip safe:
-- a row added after the migration changes the count, so the next open
-- migrates it instead of stranding the balance.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]:
-- schema lives in cipherocto crate, NOT in the stoolap fork.

CREATE TABLE IF NOT EXISTS did_migration_state (
    artifact BLOB NOT NULL,
    rows_moved INTEGER NOT NULL,
    rows_total INTEGER NOT NULL,
    completed_at_unix_ms INTEGER NOT NULL,
    PRIMARY KEY (artifact)
);
