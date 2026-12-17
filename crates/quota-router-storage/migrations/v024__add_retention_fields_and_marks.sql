-- RFC-0984 §R6: the epoch retention policy seam's document-carried fields and
-- the mark-report table stored beside the document row.
--
-- `did_registry.retention_selection` and `did_registry.retention_high_water`
-- are borsh-encoded BLOBs. Legacy rows keep NULL in both columns (read back as
-- `None` / an empty vector). Both columns are added without a DEFAULT clause so
-- the retry-safe ADD COLUMN handling (v010/v011 precedent) stays applicable.
--
-- `did_retention_marks` carries a `RetentionMarkRecord` returned by
-- `EpochAdmission::AdmittedWithMark` (RFC-0984 §R6). It is keyed by
-- `(canonical_hash, chain_id, epoch, gap)` so the same mark is idempotent and
-- multiple marks for one identity accumulate. `identity` is the RFC-0010
-- canonical DID string (`did:octo:z...`); `gap` is the `RetentionGap`
-- discriminant (1..=4). The table is beside `did_registry` and never alters
-- the signed `document_body`.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]:
-- schema lives in cipherocto crate, NOT in the stoolap fork.

ALTER TABLE did_registry ADD COLUMN retention_selection BLOB;
ALTER TABLE did_registry ADD COLUMN retention_high_water BLOB;

CREATE TABLE IF NOT EXISTS did_retention_marks (
    canonical_hash BLOB NOT NULL,
    chain_id BLOB NOT NULL,
    identity BLOB NOT NULL,
    epoch INTEGER NOT NULL,
    gap INTEGER NOT NULL,
    recorded_at_unix_ms INTEGER NOT NULL,
    PRIMARY KEY (canonical_hash, chain_id, epoch, gap)
);

CREATE INDEX IF NOT EXISTS did_retention_marks_identity_epoch_idx
    ON did_retention_marks (canonical_hash, chain_id, epoch);
