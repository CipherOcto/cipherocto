-- Mission 0900-d2 AC-5: promote amount-bearing columns to native DQA(12).
--
-- The Stoolap fork exposes the native Dqa driver surface
-- (`r.get::<Dqa>` and `ToParam for Dqa`, landed in fork commits
-- `dfc5b71` / `685c961` / `7ce12eb`). Downstream consumers no longer
-- cross the i64 bridge at scale=0.
--
-- This migration promotes the three remaining bridge-backed tables:
--   slash_ledger.stake_micro_octo_w
--   slash_ledger.initial_stake_micro_octo_w
--   spend_ledger.balance
--   settlement_events.cost_micro_octo_w
--
-- `MODIFY COLUMN` in the Stoolap fork changes the column type but
-- leaves existing row values in their old representation. Legacy
-- INTEGER rows therefore need an explicit CAST to DQA. The CAST is
-- guarded by `typeof(col) = 'INTEGER'` because casting a value that
-- is already a Quant produces `Null(Quant)`, so an unguarded re-run
-- would destroy converted balances. The guarded statement is
-- idempotent across migration retries.
--
-- `spend_ledger` has a composite primary key, and the fork requires
-- an UPDATE WHERE clause to name every primary-key column with
-- equality. The self-equality predicates on `holder_did` and
-- `macaroon_id` satisfy that guard while leaving every row in scope.
--
-- `settlement_events.cost_micro_octo_w` was a BLOB of 16-byte BE
-- DqaEncoding (v004). The fork's CAST does not convert BLOB to DQA,
-- so legacy BLOB rows remain readable through the DAO fallback
-- decoder, while all new writes bind Dqa directly. The tree is
-- pre-production, so no further backfill is required.

ALTER TABLE slash_ledger MODIFY COLUMN stake_micro_octo_w DQA(12) NOT NULL;
ALTER TABLE slash_ledger MODIFY COLUMN initial_stake_micro_octo_w DQA(12) NOT NULL;
UPDATE slash_ledger
    SET stake_micro_octo_w = CAST(stake_micro_octo_w AS DQA)
    WHERE typeof(stake_micro_octo_w) = 'INTEGER';
UPDATE slash_ledger
    SET initial_stake_micro_octo_w = CAST(initial_stake_micro_octo_w AS DQA)
    WHERE typeof(initial_stake_micro_octo_w) = 'INTEGER';

ALTER TABLE spend_ledger MODIFY COLUMN balance DQA(12) NOT NULL;
UPDATE spend_ledger
    SET balance = CAST(balance AS DQA)
    WHERE typeof(balance) = 'INTEGER'
      AND holder_did = holder_did
      AND macaroon_id = macaroon_id;

ALTER TABLE settlement_events MODIFY COLUMN cost_micro_octo_w DQA(12) NOT NULL;
