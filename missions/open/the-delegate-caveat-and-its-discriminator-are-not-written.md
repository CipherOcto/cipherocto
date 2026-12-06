---
name: the-delegate-caveat-and-its-discriminator-are-not-written
description: "RFC-0957-A2's R9 and R10 define a RevocationAuthority caveat variant carrying the cap_root_hash a delegation may revoke and an expires_at_unix_ms, and allocate discriminator 0x1A in RFC-0965's table. Neither is written: AC12 is unchecked. Unlike the other gaps RFC-0957-A2 records, this one is not blocked by any substrate gap — both halves are implementable now, independently of R3 being unevaluable. Created by RFC-0957-A2's Condition 2 and Condition 2a, which name the same work."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0965
---

# Mission `the-delegate-caveat-and-its-discriminator-are-not-written` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** ("the discriminator allocation in
RFC-0965's table") and **Condition 2a** (its R9/R10 row) when that RFC was
accepted on 2026-12-06. The two conditions name the same work, so this is one
mission and not two.

**This is the most tractable of RFC-0957-A2's open gaps**, and the only one that
is not blocked by a substrate question: AC12 records that both halves are
implementable now, independently of the fact that R3 cannot evaluate a delegation
yet.

## The gap

**R9 — the caveat.** A delegation is a `Caveat` variant named
`RevocationAuthority`, carrying the `cap_root_hash` — or the issuer's root, when
the delegation covers every capability that issuer minted — that the delegation
may revoke, and an `expires_at_unix_ms`. The variant does not exist.

**R10 — the discriminator.** The caveat's discriminator is **`0x1A`**, the first
byte of RFC-0965's reserved range `0x1A-0xCF` for future extensions, and
RFC-0965's discriminator table is to be amended to record it as allocated to
`RevocationAuthority`. The table does not record it.

RFC-0957-A2 notes that `0x1A` is named in the substrate's own code as a
_reserved_ value that some documents have treated as if it were allocated, so the
allocation must be made deliberately and the table amended in the same change.

## What this mission must do

1. Add the `RevocationAuthority` caveat variant, carrying the `cap_root_hash` (or
   the issuer's root) and an `expires_at_unix_ms`.
2. Record `0x1A` as allocated to `RevocationAuthority` in RFC-0965's discriminator
   table.
3. Do **not** implement caveat _evaluation_ here. That is R3, and it belongs to
   mission `r2-and-r3-need-an-issuer-column-and-caveat-evaluation`, which also
   owns D7's question of where the expiry clock may live.

## Acceptance

- The `RevocationAuthority` variant exists and carries both fields.
- RFC-0965's discriminator table records `0x1A` as allocated to it.
- AC12 is checked.

## References

- RFC-0957-A2 §3.3 (R9, R10), §5 (AC12), §10 Conditions 2 and 2a
- RFC-0965 — the capability extension format whose discriminator table is amended
