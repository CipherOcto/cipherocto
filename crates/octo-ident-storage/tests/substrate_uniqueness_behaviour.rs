//! What the storage substrate actually does on a uniqueness collision.
//!
//! This file exists because two in-tree comments disagreed about it, and the
//! answer decides three of RFC-0957-A2's claims. `octo-reputation`'s store
//! records that `execute` "returns `Ok(1)` on a successful INSERT — never
//! `Err`, even when the PK collides", and `octo-adapter-whatsapp`'s store
//! records that the parser rejects `ON CONFLICT`. Both describe **other**
//! tables, so neither settles `revocation_events`.
//!
//! **The engine is not in this tree, but it is a pinned dependency, so it is
//! compiled and run here.** The answer comes from executing against it rather
//! than from reading its source — which is what makes this a fact about the
//! pinned engine and not an inference about it. Engine pin at the time of
//! writing: `stoolap v0.3.2`, `CipherOcto/stoolap@feat/blockchain-sql#a8f1fd74`.
//!
//! The three facts this pins, and what each one costs:
//!
//! 1. **A PRIMARY KEY collision is NOT reported.** `execute` returns `Ok(1)`
//!    and a second row carrying the same `event_id` is written. RFC-0957-A2's
//!    R11 — "a duplicate `event_id` is a no-op" — is therefore not what the
//!    code does, and neither is AC4's idempotence half nor TV-0957-A2-3.
//! 2. **A UNIQUE INDEX collision IS reported**, as a structured
//!    `UniqueConstraint` carrying the index name and the column. So R11a's
//!    one-row-per-capability bound is enforced by the substrate. It is also
//!    matchable by **variant**, which is what `holder_registry`'s error-text
//!    matching should have used.
//! 3. **`ON CONFLICT` does not parse.** The form RFC-0977's Rule F2.1
//!    mandates cannot be written at all; the parser wants `MySQL`'s
//!    `ON DUPLICATE KEY UPDATE`, which does parse.
//!
//! These are asserted rather than printed, so a change in the pinned engine
//! fails here instead of being discovered later inside a revocation path.

use octo_storage_core::stoolap::Value;
use octo_storage_core::Database;

/// `revocation_events` exactly as `migrations/v002__create_revocation_events.sql`
/// declares it, so the findings are about the real table and not a proxy.
const DDL: &str = "
CREATE TABLE revocation_events (
    event_id             BLOB PRIMARY KEY,
    cap_root_hash        BLOB NOT NULL,
    revoked_by_did       TEXT NOT NULL CHECK (length(revoked_by_did) <= 54),
    revoker_pub          BLOB NOT NULL,
    revoked_at_millis_unix INTEGER NOT NULL,
    signature            BLOB NOT NULL
)";

const UNIQUE_INDEX: &str =
    "CREATE UNIQUE INDEX idx_unique_revocation_cap ON revocation_events(cap_root_hash)";

const INSERT: &str = "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6)";

/// A row whose `event_id` and `cap_root_hash` are independently addressable, so
/// a test can collide on either one without colliding on both.
fn row(event_id: u8, cap: u8) -> Vec<Value> {
    vec![
        Value::blob(vec![event_id; 32]),
        Value::blob(vec![cap; 32]),
        Value::text("did:octo:probe".to_string()),
        Value::blob(vec![9u8; 32]),
        Value::integer(1_700_000_000_000i64),
        Value::blob(vec![7u8; 64]),
    ]
}

fn setup() -> Database {
    let db = Database::open_in_memory().expect("open in memory");
    db.execute(DDL, vec![]).expect("create revocation_events");
    db.execute(UNIQUE_INDEX, vec![])
        .expect("create unique index");
    db.execute(INSERT, row(1, 1)).expect("baseline insert");
    db
}

/// The number of rows the table actually holds.
///
/// Counted by reading the rows back rather than by trusting `execute`'s
/// return value — `execute` reporting `Ok(1)` is exactly the behaviour under
/// test, so a count taken from it would assume the answer.
fn count(db: &Database) -> usize {
    db.query("SELECT event_id FROM revocation_events", vec![])
        .expect("row query")
        .count()
}

#[test]
fn primary_key_collision_is_not_reported_and_writes_a_second_row() {
    let db = setup();
    assert_eq!(count(&db), 1, "baseline must be one row");

    // Same event_id, different cap_root_hash: a PRIMARY KEY collision only.
    let result = db.execute(INSERT, row(1, 2));

    assert!(
        result.is_ok(),
        "the substrate reports a PRIMARY KEY collision as success; this test \
         pins that. If the pinned engine starts enforcing the primary key, \
         RFC-0957-A2's R11 stops being false and this assertion must be \
         revisited deliberately rather than relaxed."
    );
    assert_eq!(
        count(&db),
        2,
        "a duplicate event_id must leave TWO rows — this is the fact that \
         makes R11, AC4's idempotence half and TV-0957-A2-3 describe behaviour \
         the code does not have"
    );
}

#[test]
fn unique_index_collision_is_reported_as_a_structured_error() {
    let db = setup();

    // Different event_id, same cap_root_hash: a UNIQUE INDEX collision only.
    let err = db
        .execute(INSERT, row(2, 1))
        .expect_err("the unique index on cap_root_hash must refuse the second row");

    let text = format!("{err:?}");
    assert!(
        text.contains("UniqueConstraint"),
        "expected a structured UniqueConstraint error the caller can match by \
         VARIANT, found: {text}"
    );
    assert!(
        text.contains("idx_unique_revocation_cap"),
        "the error must name the index that refused, so a caller can tell which \
         constraint fired rather than guessing from text: {text}"
    );
    assert_eq!(
        count(&db),
        1,
        "a refused insert must leave the row count alone"
    );
}

#[test]
fn on_conflict_does_not_parse_and_on_duplicate_key_does() {
    let db = setup();

    // RFC-0977's Rule F2.1 mandates a conflict-tolerant insert. The form it
    // names cannot be written against this engine.
    let conflict = db.execute(
        "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING",
        row(3, 3),
    );
    let text = format!("{conflict:?}");
    assert!(
        text.contains("Parse") && text.contains("CONFLICT"),
        "expected the parser to reject ON CONFLICT, found: {text}"
    );

    // The MySQL-style form the whatsapp adapter records DOES parse, which is
    // the form a fix has available.
    db.execute(
        "INSERT INTO revocation_events VALUES ($1,$2,$3,$4,$5,$6) \
         ON DUPLICATE KEY UPDATE revoked_at_millis_unix = revoked_at_millis_unix",
        row(4, 4),
    )
    .expect("ON DUPLICATE KEY UPDATE must parse");
}
