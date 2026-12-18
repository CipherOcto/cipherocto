-- RFC-0985 §C7.1.1: published witness-signed retention anchors
-- (mission 0985-the-retention-anchor).
--
-- One anchor per identity per publication epoch: the composite primary key
-- `(canonical_hash, published_at_epoch)` enforces the publication cadence
-- chosen by that mission (at most one anchor per identity per chain epoch).
-- The five signed anchor fields plus `witness_signature` are stored verbatim;
-- the latest anchor for an identity is the row with the greatest
-- `published_at_epoch`.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]: schema lives in
-- the cipherocto crate, not in the stoolap fork.

CREATE TABLE IF NOT EXISTS did_retention_anchors (
    canonical_hash BLOB NOT NULL,
    identity BLOB NOT NULL,
    head_epoch INTEGER NOT NULL,
    head_record_hash BLOB NOT NULL,
    record_count INTEGER NOT NULL,
    root BLOB NOT NULL,
    witness_signature BLOB NOT NULL,
    published_at_epoch INTEGER NOT NULL,
    PRIMARY KEY (canonical_hash, published_at_epoch)
);
