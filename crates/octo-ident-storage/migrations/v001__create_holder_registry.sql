-- HolderRegistry schema (RFC-0957-A1 §StoolapHolderRegistry Schema), as
-- amended by RFC-0977 Amendment 1.
--
-- This migration lives in the **registry's own catalog**, in the registry's
-- own file. The registry's rows travel over the row channel (RFC-0862), and
-- a row that travels has to live in a file the channel can replicate. The
-- registry used to share the quota-router's file, which meant the registry's
-- rows travelled with the router's rows — and the router's tables are not
-- replicated at all.
--
-- **The revocation column is gone.** A revocation is a row in
-- `revocation_events` (RFC-0977 Amendment 1), not a field on this one. The
-- reason is not tidiness: a row that is *updated* is a row that can be
-- *replayed*, and a stale holder row that arrives after a revocation would
-- clear it. A capability that revives is worse than one that was never
-- revoked. This is a clean break — the old shape is deleted in the same
-- change, with no window and no dual-write period, because there is no
-- deployment to be compatible with.
--
-- **The table is APPEND ONLY.** A holder row is written at the mint and is
-- never updated and never deleted (RFC-0977 Amendment 1), and the substrate
-- enforces that rather than trusting the writer: an append-only table
-- refuses `DELETE`, `TRUNCATE` and `DROP` (RFC-0978 Rule R12, RFC-0977 Rule
-- S8). The registry's rows travel over the row channel, and a channel that
-- can delete a row can delete a revocation.
--
-- Stoolap parser does NOT support `UNIQUE ... WHERE`; we rely on NULL
-- semantics: NULL `ask_id` rows are excluded from the UNIQUE constraint,
-- so multiple non-market Bearer/V1 records are allowed; market-bound
-- records (ask_id IS NOT NULL) are uniquely keyed by (ask_id, kind).

CREATE TABLE holder_registry (
    cap_root_hash       BLOB PRIMARY KEY,        -- 32 bytes
    kind                INTEGER NOT NULL,
    holder_did          TEXT NOT NULL,
    holder_pub          BLOB NOT NULL,           -- 32 bytes
    audience_did        TEXT NOT NULL,
    caveats_canonical   BLOB NOT NULL,
    ask_id              BLOB,                    -- 32 bytes nullable
    mint_at_millis_unix INTEGER NOT NULL,
    ttl_millis_unix     INTEGER NOT NULL
) APPEND ONLY;

-- UNIQUE composite on (ask_id, kind) — NULL ask_id rows are excluded by
-- Stoolap's NULL semantics, so non-market records are allowed duplicates,
-- market-bound records (ask_id IS NOT NULL) are uniquely keyed.
CREATE UNIQUE INDEX idx_unique_ask_kind ON holder_registry(ask_id, kind);

CREATE INDEX idx_holder_pub ON holder_registry(holder_pub);
