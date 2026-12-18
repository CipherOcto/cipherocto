-- RFC-0985 §C7: the persistent per-identity epoch retention ledger
-- (mission 0985-retention-ledger-storage).
--
-- One ledger per identity, keyed by the identity's canonical hash. Records are
-- the RFC-0985 §C7.1 record fields plus the root key's signature over
-- `RETENTION_RECORD_SIGNATURE_DOMAIN || dcs(record)`. They are read back in
-- ascending `epoch` order.
--
-- `pruned` distinguishes the presented ledger (records not pruned from the
-- oldest end) from the full written prefix a `RetentionAnchor` commits to. A
-- policy prune marks rows pruned; it never deletes them, so the anchor's
-- `root` and `record_count` never change.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]: schema lives in
-- the cipherocto crate, not in the stoolap fork.

CREATE TABLE IF NOT EXISTS did_retention_ledger (
    canonical_hash BLOB NOT NULL,
    epoch INTEGER NOT NULL,
    identity BLOB NOT NULL,
    previous BLOB NOT NULL,
    body BLOB NOT NULL,
    signature BLOB NOT NULL,
    pruned INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (canonical_hash, epoch)
);

CREATE INDEX IF NOT EXISTS did_retention_ledger_presented_idx
    ON did_retention_ledger (canonical_hash, pruned, epoch);
