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

-- **The revoker's DID is length-bounded, and the bound is measured, not
-- guessed.** A canonical DID is `did:octo:z<base58btc(blake3(..))>`: ten
-- characters of prefix and at most 44 of base58, so 54 is the ceiling. The
-- measured range over 20 000 derived keys is 53..54 characters, and a gate in
-- the registry's tests re-derives and asserts it. The writer cannot produce a
-- longer DID at all — `RevocationRecord::check` refuses a record whose DID is
-- not the one its key derives — so this bound denies nothing a legitimate
-- revocation carries. It exists for the rows this crate does not author: a
-- snapshot segment, or a handle that reaches past the composition root.
--
-- **The BLOB columns are deliberately NOT bounded here.** The pinned substrate
-- cannot express a byte-length bound on a BLOB: `length()` on a 32-byte BLOB
-- returns 41, and `octet_length()` does not exist, so a `CHECK` on those
-- columns would refuse every legitimate row. Their sizes are fixed by the
-- Rust types that write them, and that is recorded rather than papered over
-- with a constraint whose meaning was never measured.
CREATE TABLE revocation_events (
    event_id             BLOB PRIMARY KEY,        -- 32 bytes; the content address
    cap_root_hash        BLOB NOT NULL,           -- 32 bytes; the capability
    revoked_by_did       TEXT NOT NULL            -- the revoker's canonical DID
                          CHECK (length(revoked_by_did) <= 54),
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
