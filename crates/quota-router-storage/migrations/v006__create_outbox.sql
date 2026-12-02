-- Outbox table (RFC-0957-A1 §Outbox).
-- Cipherocto-side migration per [[stoolap-general-purpose-db]] red line.
-- **The same-transaction note is corrected.** It used to say the outbox is
-- in the same transaction as the holder_registry inserts + settlement event
-- append + chain_tip CAS. No code implements that atomicity: the outbox is
-- written by its own path, and the holder registry is not in this catalog
-- any more (it has its own file and its own catalog — RFC-0977 Amendment 1
-- — so it could not have shared a transaction with this table even if it
-- did).
--
-- What is true: the outbox entry is **durable**. A crash between the write
-- and the delivery leaves the entry in the table, and the outbox worker
-- (sub-mission 0959-c) replays it on restart. The at-least-once delivery
-- property does not depend on a shared transaction, and it does not depend
-- on the registry.

CREATE TABLE outbox (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    buyer_did     TEXT    NOT NULL,
    payload       BLOB    NOT NULL,            -- canonical_ser(MarketDeliveryEnvelope)
    attempts      INTEGER NOT NULL DEFAULT 0,
    created_at_millis_unix INTEGER NOT NULL,
    last_attempt_millis_unix INTEGER,
    flagged_for_intervention INTEGER
);

CREATE INDEX idx_outbox_buyer ON outbox(buyer_did);
