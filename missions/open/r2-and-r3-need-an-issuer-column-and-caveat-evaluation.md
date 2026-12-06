---
name: r2-and-r3-need-an-issuer-column-and-caveat-evaluation
description: "RFC-0957-A2's R2 (issuer) and R3 (delegate) authority branches are unevaluable, so R4a refuses them outright and R1 is the only working revoke path. The registry holds no issuer column and evaluates no delegation caveat, so an issuer cannot revoke a capability it minted. This mission adds the issuer column and the caveat evaluation R2 and R3 need, and discharges D3's availability cost. Created by RFC-0957-A2's Condition 2 on its acceptance."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0957-A1
---

# Mission `r2-and-r3-need-an-issuer-column-and-caveat-evaluation` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** when that RFC was accepted on
2026-12-06. This is not a defect found in review; it is work the accepted
amendment names as owed.

**Its sibling dependency has landed (2026-12-06).** The `RevocationAuthority`
caveat and its `0x1A` discriminator exist, AC12 is checked, and that mission is
closed and archived. **What is left here is the evaluator for a variant that
already ships**, plus the issuer column — and the variant's shipping without an
evaluator is what makes this mission's ordering safe: `CaveatRefusal::EvaluatorNotFound`
refuses it fail-closed in the meantime.

## The gap

RFC-0957-A2's R2 lets an **issuer** revoke a capability it minted, and R3 lets a
**delegate** revoke one its delegation covers. Neither branch can be evaluated
today: the registry holds no issuer column, and it evaluates no delegation
caveat. R4a therefore makes both branches **refuse** — an unevaluable branch
MUST refuse rather than accept, because accepting one would accept every revoke.

The cost is recorded as **D3**: R1 is left as the only revoke path, so a stolen
**holder** key is a permanent registry-wide weapon with no compensating issuer
path. That is the same exposure as D8, reached from the other side.

## Scoped against the tree — what adding the issuer column actually entails

`HolderRecord` (`crates/octo-cap-macaroon/src/holder_record.rs:31-74`) has
`cap_root_hash`, `kind`, `holder_did`, `holder_pub`, `audience_did`,
`caveats_canonical`, `ask_id`, `mint_at_millis_unix` and `ttl_millis_unix` — and
**no issuer field**. The `holder_registry` table
(`crates/octo-ident-storage/migrations/v001__create_holder_registry.sql:32-42`)
has the same nine columns and **no issuer column**. The premise is confirmed:
nothing in the registry names who minted a capability, and `cap_root_hash` is a
hash of the credential, so the issuer is not recoverable from it. A new column is
required; it cannot be derived.

Four things follow that the RFC does not say:

**1. The issuer must be captured at mint time, which makes this a mint-path
change and not only a schema change.** Nothing writes an issuer today, so the
path that inserts a holder row must start supplying one. That path's provenance is
exactly what D9 records as unconstrained — an attacker who can insert a holder row
with an `issuer_did` of their choosing would be authorised by R2 to revoke that
capability. **The issuer column therefore widens D9's exposure rather than
narrowing it, and D9 has to be re-examined in the same change.** An issuer column
written on trust is worse than no issuer column, because it manufactures
authority that R1 does not check.

**2. `holder_registry` is declared `APPEND ONLY`, so the column cannot be added
casually.** The table carries `) APPEND ONLY;` at
`v001__create_holder_registry.sql:42`, and RFC-0978's R12 makes an append-only
table refuse a replicated `DELETE`, `TRUNCATE` and `DROP`. This mission must say
how the new shape is reached — whether a local migration may rebuild the table,
and what the replicated path does with a shape change — rather than assuming an
`ALTER TABLE ADD COLUMN` is available. The tree is pre-production, so the answer
is a clean break, but the migration mechanism still has to be stated.

**3. Adding a field to `HolderRecord` changes its serialization.** The struct
derives `Serialize`/`Deserialize`, and the `holder_pub` comment
(`holder_record.rs:47-53`) records that field types were once changed precisely
because they altered the gossip bytes. This mission must state whether the
`HolderRecord` encoding is on any wire or fixture, and if it is, whether the
change is a clean break under BLUEPRINT §Compatibility or needs a new shape. It
must not discover the answer by breaking a fixture.

**4. There are two expiry caveats, and R3 needs the right one.**
`HolderRecord::ttl_millis_unix` documents that it "MUST match the credential's
`Caveat::BeforeMillis(u64)` caveat", while the `Caveat` enum also carries
`Before(UnixTimeSecs)`. R3's `expires_at_unix_ms` is millisecond-based, so this
mission must use the millisecond caveat and say which of the two it is reading —
and D7's question about where the clock may live applies to whichever it chooses.

**The caveat this mission evaluates was created by a sibling mission, and it has
landed.** `RevocationAuthority` and its `0x1A` discriminator were owned by
`the-delegate-caveat-and-its-discriminator`, now closed and archived under that
name; its former slug is recorded in `missions/slug-redirects.md`. That mission
also recorded that shipping the variant without an evaluator fails closed, which
is the property this mission's work will replace with a real evaluation. **This
mission no longer waits on it.**

1. Add the **issuer** column the registry needs to evaluate R2, and state what
   it holds and who may write it. D9 records that holder-row provenance is not
   constrained by this amendment, so the issuer column's provenance needs the
   same scrutiny: an attacker who can insert a holder row with an issuer of their
   choosing would be authorised by R2 to revoke that capability.
2. Implement **caveat evaluation** for R3 against the `RevocationAuthority`
   caveat that mission `the-delegate-caveat-and-its-discriminator` created.
   That mission owned the variant and its discriminator, and is closed; this one
   owns evaluating it.
3. Decide what R4a does once R2 and R3 are evaluable. R4a's refusal is a
   consequence of unevaluability, not a permanent design choice, and the rule
   must say which branch it still refuses and why.
4. Address **D7** at the same time: no wall clock enters the apply path or the
   read predicate today, and R3's `expires_at_unix_ms` needs one. D7 records
   that the writer's clock-skew tolerance is unspecified the moment R3 lands, and
   RFC-0977 keeps every clock out of the apply path. The expiry check must
   therefore be stated as a **writer-side precondition**, not a peer-side apply
   decision, or determinism breaks.

## Acceptance

- R2 evaluates: an issuer can revoke a capability it minted, and cannot revoke
  one it did not.
- R3 evaluates: a delegate can revoke only what its caveat covers, and an
  expired delegation is refused.
- R4a states which branches still refuse, and why.
- D3 and D7 are discharged or re-recorded with the remaining exposure stated.
- The expiry evaluation does not put a wall clock in the peer's apply path or
  read predicate.

## References

- RFC-0957-A2 §3.1 (R1–R4a), §4 (D3, D7, D9), §5 (AC3), §10 Condition 2
- RFC-0957-A1 — the holder registry this amends
- RFC-0977 — the determinism requirements that keep clocks out of the apply path
