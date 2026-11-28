-- RFC-0976 Phase 3 (the unverified marker): the spend ledger's marker set.
--
-- A row whose holder DID cannot be re-derived from a key is **kept** — a
-- balance is never destroyed by a doubt — but it is **marked**, it is
-- **excluded from the verified aggregate**, and it is **reported** to the
-- operator. This table is where the marks live, so that a mark survives a
-- restart: a marker that lives only in memory is a marker a restart erases,
-- and a doubt a restart erases is a doubt the operator never learns about.
--
-- `macaroon_id` is stored alongside the marker so the operator report can
-- name the balance the marked row holds. The marker type itself carries
-- only the record's key (RFC-0976 §The unverified marker); the join key is
-- the artifact's business.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]:
-- schema lives in cipherocto crate, NOT in the stoolap fork.

CREATE TABLE IF NOT EXISTS unverified_identity_markers (
    artifact BLOB NOT NULL,
    record_id BLOB NOT NULL,
    stored_identity BLOB NOT NULL,
    reason BLOB NOT NULL,
    observed_at_unix_ms INTEGER NOT NULL,
    macaroon_id BLOB NOT NULL,
    PRIMARY KEY (artifact, record_id)
);

CREATE INDEX IF NOT EXISTS unverified_identity_markers_reason_idx
    ON unverified_identity_markers (reason);
