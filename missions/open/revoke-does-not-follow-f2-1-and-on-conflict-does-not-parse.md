---
name: revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse
description: "RFC-0957-A2's R11a follows RFC-0977's Rule F2.1. The reuse is now implemented: a second revoke of the same capability writes the first row's bytes, so the write is byte-identical and the duplicate insert is a no-op. The error-text match that swallowed any uniqueness violation is closed at the writer and at the holder insert paths alike. What remains is the insert form F2.1 names — ON CONFLICT DO NOTHING does not parse on the pinned engine, and the same outcome is reached by the reuse plus a variant-matched refusal — and the peer-side key conflict, which the substrate does not report at all and which the sibling mission owns. Created by RFC-0957-A2's Condition 2a."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0977
---

# Mission `revoke-does-not-follow-f2-1-and-on-conflict-does-not-parse` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2a** when that RFC was accepted on
2026-12-06. **The substrate question had to be settled before any fix was
chosen** — and it has been, by executing against the pinned engine rather than
by reading it. **The reuse landed on 2026-12-06**, and with it the mission's reason to
exist. What keeps it open is narrower: the insert form F2.1 names cannot be
written on the pinned engine, and the peer-side key conflict the reuse moved
out of the writer is not reported by the substrate at all — that half is owned
by `a-peer-can-hold-two-revocation-rows-for-one-capability`.

**The mission was renamed 2026-12-06**, from
`revoke-does-not-follow-f2-1-and-the-substrate-may-not-enforce-uniqueness`. The
old slug's second clause is **false of the tree**: the substrate does enforce
uniqueness on `cap_root_hash`. The slug is not kept, because a mission's name is
the first thing a reader sees and a path is not the place to leave a claim the
tree has answered. Its two references — this file and RFC-0957-A2's §10 mission
table — are updated.

## The gap

RFC-0957-A2's R11a requires that a capability hold at most one revocation event
row, by RFC-0977's Rule F2.1 mechanism: the writer **reuses** the first event
row's `revoked_at_millis_unix` and its signature so the second write is
**byte-identical** and carries the same content address, and the insert is
**conflict-tolerant**. F2.1 states why — without the reuse, "the second revoke
would carry a different wall clock, hash to a different address, and collide with
the uniqueness constraint as a **violation** rather than a no-op".

**The code did neither.** `revoke()` in
`crates/octo-ident-storage/src/holder_registry.rs` took the record from the
caller, never read an existing row to reuse its timestamp or signature, issued a
plain `INSERT`, and swallowed any error whose text contained
`UNIQUE`/`unique`/`PRIMARY`/`PrimaryKey` — which hid a violation of **any**
uniqueness constraint the same way. The text match and the silence are both
fixed; see §The no-op and the violation are now told apart.

## The substrate question is SETTLED (2026-12-06) — it was answerable here all along

**The mission's premise that "this tree cannot give the answer" was wrong.** The
Stoolap fork's source is not in this tree, but the engine is a **pinned
dependency** (`stoolap = { git = "https://github.com/CipherOcto/stoolap", branch =
"feat/blockchain-sql" }`, workspace-wide), so it is compiled and run by this
tree's tests. The answer comes from **executing** against it, not from reading
it. `crates/octo-ident-storage/tests/substrate_uniqueness_behaviour.rs` now pins
all three facts against the real `revocation_events` DDL.

Engine pin at the time of writing: `stoolap v0.3.2`,
`CipherOcto/stoolap@feat/blockchain-sql#a8f1fd74`.

**1. A PRIMARY KEY collision is NOT reported, and writes a second row.**
`execute` returns `Ok(1)` and the table holds two rows. This confirms
`octo-reputation`'s comment exactly, and it is the more serious of the two
findings: **RFC-0957-A2's R11 — "a duplicate `event_id` is a no-op" — is not
what the code does**, and neither is AC4's idempotence half nor TV-0957-A2-3.

**2. A UNIQUE INDEX collision IS reported, as a structured error.**
`Err(UniqueConstraint { index: "idx_unique_revocation_cap", column:
"cap_root_hash", value: ... })`. **So R11a's one-row-per-capability bound IS
enforced by the substrate**, which withdraws the doubt D6, R11a and AC8 all
recorded: the per-capability half is a real bound, not a requirement the
substrate may not meet. The error is also matchable **by variant**, and names
the index that refused — which is what `holder_registry`'s error-text matching
should have used instead of scanning for `UNIQUE`/`unique`/`PRIMARY`/`PrimaryKey`.

**3. `ON CONFLICT` does not parse.** The parser answers `expected DUPLICATE
after ON, got 'CONFLICT'`. **The conflict-tolerant form RFC-0977's Rule F2.1
mandates cannot be written at all.** MySQL's `ON DUPLICATE KEY UPDATE` does
parse, which is the form a fix has available.

**What this means for the guarantee, stated precisely.** A genuine duplicate
revocation — the same record, so the same `event_id` **and** the same
`cap_root_hash` — is still refused, because the unique index on `cap_root_hash`
catches it. So the **outcome** R11a wants holds, but **through a different
constraint than R11 names**. That difference is not cosmetic: a row whose
`event_id` is not the content address of the record it carries is _unattributed_
by `attribution()`'s `address_matches()` check, and such rows are not
deduplicated by either constraint. R11 should say what actually enforces
idempotence.

## The substrate question, which came first — SUPERSEDED by the section above

**Every conditional in this section is now answered, and none of its conclusions
is live.** It records the doubt as it stood before the probe, and it is kept
because it is the reason the probe was needed. Read the section above for the
answer; read this one only for why the question arose.

Two in-tree comments put both halves of R11a in doubt:

- `crates/octo-adapter-whatsapp/src/store.rs:1431-1434` records that Stoolap's
  parser "only accepts MySQL-style `ON DUPLICATE KEY UPDATE`" and **rejects** the
  `ON CONFLICT (…)` form with `expected DUPLICATE after ON, got 'CONFLICT'`. The
  conflict-tolerant form F2.1 mandates may not be parseable at all.
- `crates/octo-reputation/src/store/stoolap.rs:380-384` records that `execute`
  **"returns `Ok(1)` on a successful INSERT — never `Err`, even when the PK
  collides"**, and gives that as the reason that crate upserts by
  select-then-INSERT-or-UPDATE.

**If the second fact holds for `revocation_events`, the swallow never fires and a
second revoke writes a second row** — which would mean `UNIQUE(cap_root_hash)` is
not enforced through this path at all, that D6's "one row per capability" bound
is not a bound, and that AC8 describes the wrong defect. R11 and R11a both rest
on the same behaviour, so a duplicate `event_id` would be written as a second row
too, and G5, AC4 and TV-0957-A2-3 would all describe behaviour the code does not
have.

Neither fact is established: the Stoolap fork is not in this tree, and both
comments describe **other** tables. RFC-0957-A2 records the question as open and
withdraws any claim that the constraint is enforced.

## What this mission must do

1. ~~**Settle the substrate's behaviour**~~ — **DONE 2026-12-06**, by
   `tests/substrate_uniqueness_behaviour.rs`. `execute` does **not** report a PK
   collision and writes a second row; it **does** report a unique-index collision
   as a structured `UniqueConstraint` naming the index; and `ON CONFLICT` does
   not parse. See the section above.
2. ~~If the constraint is **not** enforced, make `revoke()` write in a way that
   cannot produce a second row — a select-then-write like `octo-reputation`'s, not
   a conflict-tolerant insert the parser may reject.~~ **MOOT 2026-12-06** — the
   constraint **is** enforced, so the select-then-write this item proposed is not
   needed for correctness.
3. If it **is** enforced, make the second revoke reuse the first row's timestamp
   and signature so the write is byte-identical, per F2.1. **DONE 2026-12-06.**
   `revoke()` reads the row the capability already has and writes **that row's
   bytes** when there is one, so the second write carries the first revocation's
   `revoked_at_millis_unix`, its signature and its content address. The proof is
   `a_second_revoke_of_the_same_capability_reuses_the_first_row`, which asserts on
   the **stored** row and not only on the return value, and which is
   mutation-checked: with the reuse removed it fails with the key conflict.
   **The insert form F2.1 names is still not written**: `ON CONFLICT DO NOTHING`
   does not parse on the pinned engine, so the same outcome is reached by the
   reuse plus a variant-matched refusal.
4. ~~Either way, stop recognising a duplicate by matching the error **text**.~~
   **DONE 2026-12-06, and the item's own claim was false when it was written.**
   `revoke()` now matches
   `octo_storage_core::stoolap::Error::UniqueConstraint { index, .. }` **by
   variant and by index name** (`UNIQUE_REVOCATION_INDEX`), instead of scanning
   the formatted message for `UNIQUE`/`unique`/`PRIMARY`/`PrimaryKey`. The
   text match swallowed a violation of **any** uniqueness constraint as a
   successful no-op; the variant match makes the no-op mean what it says.
   **A primary-key collision is deliberately NOT treated as a no-op**, because
   `event_id` is the content address and a PK collision would mean the same
   revocation was written twice under one key — the defect R11 is about, and
   the one case that must not be masked. The `revocation_proofs` vectors pass,
   including `tv_0977_7`. **The same defect was still live on the holder insert
   paths**: `classify_insert_err` scanned the formatted message for
   `UNIQUE` / `unique` / `PRIMARY` / `PrimaryKey` and classified any error
   containing one of those words as `AlreadyExists`. It now matches
   `Error::UniqueConstraint` and `Error::PrimaryKeyConstraint` **by variant**.
   So the acceptance bullet below — "no code path recognises a duplicate by
   matching error text" — was **untrue when it was ticked**, and is true now.
5. ~~Re-state D6's per-capability half and R11's demonstrated-behaviour claim
   against the answer.~~ **DONE 2026-12-06**, in RFC-0957-A2's A2.20. R11's
   **stated mechanism** is withdrawn and its **requirement** is not: the PK
   collision R11 assumed is not reported, but the content address covers
   `cap_root_hash`, so two rows can share an `event_id` only if they also share
   a `cap_root_hash`, which the unique index refuses — R11's outcome holds
   through a different constraint than R11 names, and is now demonstrated.
   R11a's doubt is withdrawn: the per-capability bound IS substrate-enforced,
   so a second revoke cannot write a second row. **AC8 stays unchecked**, because
   F2.1's reuse is still unimplemented.

## The no-op and the violation are now told apart (2026-12-06)

**The reporting half of R11a is implemented at the writer.** On a unique-index
collision, `revoke()` reads the existing row's `event_id` back and compares it
with the one being written:

- **Equal** — the byte-identical replay that F2.1's reuse is meant to produce.
  One row, state unchanged, **no error** (R11). Proved by `tv_0977_7`.
- **Different** — a second revocation with a different content address. Returned
  as the new `RegistryError::RevocationKeyConflict`, and **no row is written**.
  Proved by `a_different_revocation_of_the_same_capability_is_a_key_conflict`.

**This implements R11a rather than amending it.** R11a already says: "R11a's
no-op applies to the byte-identical replay that F2.1's reuse produces; **it does
not license silence about a conflicting row**", and it names **key conflict** as
a cause the error surface MUST carry, per RFC-0978's Rule R9. The variant is
separate from `Storage` precisely so a caller does not have to parse a string to
tell the two apart.

**The new proof was mutation-checked.** With the conflict arm weakened back to
the pre-fix `Ok(())`, the proof fails with `got: Ok(())`; with the arm restored
it passes. A gate that cannot fail is not a gate, and this one can.

**That consequence has now happened, and it went further than this section
predicted.** With the reuse implemented, a second revoke of the same capability
is byte-identical and reaches the no-op arm, so the writer's conflict arm is no
longer reachable through `revoke()` — it needs a row this method did not write.
**The gate that asserted the writer conflict was therefore rewritten, not
deleted**: it is now `a_second_revoke_of_the_same_capability_reuses_the_first_row`,
and it is mutation-checked. **And the peer side turned out to be worse than
"the cause must move there"**: the substrate does not report a unique-index
conflict on the apply path at all, so a peer installs a second revocation row
for one capability in silence. That is owned by
`a-peer-can-hold-two-revocation-rows-for-one-capability`.

## Acceptance

- A test demonstrates that a second revoke of the same capability leaves **one**
  row. **MET 2026-12-06** — `a_second_revoke_of_the_same_capability_reuses_the_first_row`
  asserts one row, no error, and that the stored row still carries the **first**
  revocation's content address and timestamp. **The substrate half is confirmed
  at the writer** — the unique index refuses a second row — and **false at a peer**,
  which the sibling mission owns.
- A duplicate `event_id` leaves one row, the state unchanged, and no error.
  **MET** — `tv_0977_7`, and the equal-arm of the read-back.
- A **different** revocation of the same capability is reported as a key
  conflict, writes no row, and leaves the first row standing. **SUPERSEDED at
  the writer, and unmet at a peer.** With the reuse, a second revoke of the same
  capability is a no-op by rule, so the writer's conflict arm needs a row this
  method did not write and is retained as a reported cause rather than deleted.
  At a peer the substrate installs the second row in silence — see
  `a-peer-can-hold-two-revocation-rows-for-one-capability`.
- No code path recognises a duplicate by matching error text. **MET as of
  2026-12-06, and it was not met before** — `classify_insert_err`, used by both
  holder insert paths, still scanned the formatted message. It now matches the
  structured variants.
- TV-0957-A2-3 is executed — one row, state unchanged, no error, by `tv_0977_7`
  and `tv_0977_2`. **MET.** **AC8 stays unchecked** for two reasons that are now
  both sharper: the insert form F2.1 names cannot be written on the pinned
  engine, and the peer-side key conflict is not reported at all.
- D6's per-capability half is restated against the settled answer. **MET** —
  RFC-0957-A2's D6 row, AC13 and §14 (A2.20, A2.24).

## References

- RFC-0957-A2 §3.4 (R11, R11a), §4 (D5, D6), §5 (AC8), §13, §15
- RFC-0977 — Rule F2.1, and the `UNIQUE(cap_root_hash)` requirement
- `crates/octo-ident-storage/src/holder_registry.rs` — `revoke()`, the
  unique-index arm, and the read-back that tells the two collisions apart
- `crates/octo-ident-storage/migrations/v002__create_revocation_events.sql` — the
  unique index whose enforcement is in question
- The sibling mission
  `nothing-bounds-revocation-growth-and-a-stolen-revoker-key-revokes-forever`
  reads this mission's answer before bounding growth
