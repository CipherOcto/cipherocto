-- RFC-0873 §Data Migration Mechanism, item 4: the old-to-new mapping a
-- DID migration records, for the artifacts whose rows live in SQL.
--
-- The spend ledger's key includes a DID (RFC-0873 Rule F9), so a row
-- filed under a retired spelling is rewritten onto the canonical key.
-- The rewrite moves a balance, and the mapping is what says which
-- balance became which: a holder that was prepaid under a legacy
-- spelling must still find its balance, and an operator that filed the
-- row must be able to see where it went.
--
-- `artifact` names the table the mapping belongs to, so one schema can
-- carry the mappings of several artifacts without them colliding.
--
-- Cipherocto-side migration per [[stoolap-general-purpose-db]]:
-- schema lives in cipherocto crate, NOT in the stoolap fork.

CREATE TABLE IF NOT EXISTS did_migration_map (
    artifact BLOB NOT NULL,
    old_did BLOB NOT NULL,
    new_did BLOB NOT NULL,
    -- The row's scope within the artifact: the macaroon id for the spend
    -- ledger. The ledger's row key is `(holder_did, macaroon_id)`, so one
    -- holder DID can carry several rows -- one per macaroon -- and the
    -- mapping has to be able to say which of them a row was. Without the
    -- scope in the key, two rows for one holder and two macaroons would
    -- collide on the primary key and the migration would fail.
    scope BLOB NOT NULL,
    PRIMARY KEY (artifact, old_did, scope)
);
