-- The revocation events table (RFC-0977 §Data Structures).
--
-- A revocation is a **row**, not a field on the holder row. The row is
-- written once and never updated and never deleted: a revocation that
-- disappears is a capability that revives.
--
-- The primary key is the **content address** of the record's unsigned
-- canonical bytes (RFC-0977 Amendment 2, Rule R5): the same revocation
-- written twice is one row, and two nodes that receive the same revocation
-- agree on its key without talking to each other.
--
-- `cap_root_hash` is UNIQUE as well: one revocation event per capability.
-- A second revocation of the same capability is refused rather than written,
-- so the writer reuses the first event row's timestamp and signature and the
-- second row is byte-identical to the first (RFC-0977 §Algorithms, step 5).

CREATE TABLE revocation_events (
    event_id             BLOB PRIMARY KEY,        -- 32 bytes; the content address
    cap_root_hash        BLOB NOT NULL,           -- 32 bytes; the capability
    revoked_by_did       TEXT NOT NULL,           -- the revoker's canonical DID
    revoker_pub          BLOB NOT NULL,           -- 32 bytes; the verifying key
    revoked_at_millis_unix INTEGER NOT NULL,      -- informational; orders nothing
    signature            BLOB NOT NULL            -- 64 bytes; over the content address
) APPEND ONLY;

-- **The table is APPEND ONLY.** A revocation is written once and never
-- leaves (RFC-0977 Rule L1), and the substrate enforces that rather than
-- trusting the writer: an append-only table refuses `DELETE`, `TRUNCATE` and
-- `DROP` (RFC-0978 Rule R12, RFC-0977 Rule S8). A revocation that could be
-- deleted is a revocation that can be replayed away.
--
-- One revocation event per capability. The UNIQUE constraint is the whole
-- of Rule F2.1's second half: a second revocation of the same capability
-- collides here, so the writer reuses the first event row and the second
-- write is a no-op.
CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash);
