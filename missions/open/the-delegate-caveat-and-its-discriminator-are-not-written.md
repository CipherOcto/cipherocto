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

**Closed (2026-12-06).** Both halves landed and **AC12 is checked.**

**The variant.** `Caveat::RevocationAuthority` exists in
`crates/octo-cap-macaroon/src/caveat/mod.rs` with its `hex_id_32` serde form,
its `canonical_ser` arm, its `CaveatName` mirror, its `time_bounds`
classification and its `parent_caveat_implies` narrowing rule, covered by
`tv_cf_hex_arm_acceptance.rs`. All five `tv_cf_*` vectors are green, including
the `tv_cf_23` sentinel — the arm's canonical encoding is **covered rather than
merely declared**. 436 lib tests pass; clippy and fmt are clean.

**The discriminator.** `0x1A` is recorded in RFC-0965's table, which also gained
the `0x19` `PolicyReference` row it had omitted and a corrected envelope range.
Finding 5 below records that `0x1A` was **contested** — `payment.rs` claimed it
for `PaymentCaveat` — and how that was resolved: RFC-0871 Phase 5 places
`PaymentCaveat` in the `0x1A`-`0xCF` **range** and names no byte, so the claim was
the comment's inference rather than an allocation, and A2's normative R10 stands.
The comment is corrected.

**Evaluation is deliberately not implemented**, which R4a makes safe: no
evaluator is registered, so `CaveatRefusal::EvaluatorNotFound` refuses the caveat
fail-closed. R3's evaluation stays with mission
`r2-and-r3-need-an-issuer-column-and-caveat-evaluation`.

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

## Scoped against the tree — four things the RFC does not say

These were found by reading the code the variant lands in, and each one would
turn a small change into a broken one.

**1. The variant belongs in `octo-cap-macaroon`, not a new crate.**
`crates/octo-cap-macaroon/src/caveat/mod.rs:88-91` holds `pub enum Caveat`, and
RFC-0965's v1.4 per-extension layout names `crates/octo-cap-macaroon/` as one of
the per-extension crates that owns `Caveat` enum variants. A2's R9 says
`RevocationAuthority` is a `Caveat` variant, so it lands here. The enum is
`#[non_exhaustive]`, so adding an arm is additive.

**2. The serde form is the trap, and the file says so.**
The enum is `#[serde(tag = "type", content = "value")]` and every arm carries a
`#[serde(rename = "…")]`. A 32-byte hash arm needs `with = "crate::hex_id_32"`:
the comment at `mod.rs:126-129` records that without it "the emitter wrote a
64-hex string and the input form demanded a 32-element array, so the arm rejected
the hex it produced". `cap_root_hash` is exactly that shape, so the arm will
reject its own canonical encoding unless the attribute is applied. The variant
must also be mirrored in `CaveatName` (`mod.rs:409`).

**3. A sentinel test will fail, and it is meant to.**
`crates/octo-cap-macaroon/tests/tv_cf_hex_arm_acceptance.rs:385-387` states: "The
sentinel is the enum's LAST variant, read from the enum declaration rather than
hard-coded. **If a new final variant lands, this fails until the scan is
confirmed to reach it.**" Adding `RevocationAuthority` as the last arm breaks
`tv_cf_23_hex_scan_reaches_the_final_caveat_variant` until the hex scan and the
canonical encoding cover the new arm. That failure is the test doing its job, not
a regression to suppress — the new arm's canonical encoding has to be written and
covered, not merely declared.

**4. RFC-0965's envelope range is already stale, and allocating 0x1A makes it
worse.** RFC-0965's caveat envelope comment says
`discriminator_byte: u8 // 1 byte, ∈ [0x01, 0x18] ∪ [0xD0, 0xFF]`, while the same
RFC's §1 says `0x19` is allocated to `PolicyReference` and counts 22 distinct
bytes. The comment was already wrong before this mission. Allocating `0x1A` means
amending the discriminator table **and** that envelope comment, and the
pre-existing staleness should be corrected in the same change rather than
extended.

**5. `0x1A` is not free, and this mission's premise is wrong as written.**
RFC-0957-A2's R10 allocates `0x1A` to `RevocationAuthority` as "the first byte
of RFC-0965's reserved range `0x1A-0xCF`". The range is stated correctly. **The
byte is already claimed.** `crates/octo-cap-macaroon/src/caveat/payment.rs:49`
records `PAID_QUERY_CAVEAT_NAME` as the "**First slot in the `0x1A`-`0xCF`
reserved range** per RFC-0871 §Implementation Phases Phase 5", and
`payment.rs:75` documents `PaymentCaveat` as carrying "RFC-0965 reserved
discriminator `0x1A`". RFC-0871:668 records `PaymentCaveat` against the
`0x1A-0xCF` range without naming a byte, so the _authoritative_ record does not
pin `0x1A` to Payment — but the substrate's own code does, and two caveat types
claiming one discriminator byte is not a state any allocation table can record.

**The collision is at the envelope, not in this crate's encoding, and that
bounds the damage.** `Caveat::canonical_ser` (`mod.rs:938`) emits **string** type
tags — `{"type": "vault", "value": ...}` — and no arm emits a discriminator byte.
RFC-0965's `discriminator_byte: u8` lives in the caveat **envelope**
(`0965-capability-extension-format.md:182`), which this crate does not implement.
So allocating `0x1A` to `RevocationAuthority` would not corrupt any signature or
`capability_id` computed today; it would make the envelope allocation ambiguous
for whoever implements that envelope, which is the same class of defect as the
two-encodings problem A2 warns about at its §3.2 — the ambiguity is latent until
the envelope lands, and then it is a wire bug.

**RFC-0965's table is missing more than `0x1A`.** The table allocates `0x10`-`0x19`
and records nothing for `Payment` or `AssetBinding`, both of which are live
`Caveat` variants with `CaveatName` arms (`mod.rs:409`). So the table is behind
the code by at least two variants, and the envelope comment's `[0x01, 0x18]` range
is behind it by one more. **This mission cannot correct that by allocating
`0x1A`**, because doing so would resolve an existing ambiguity in the wrong
direction.

**No implementation of RFC-0965's caveat envelope exists in the tree, so the
collision has zero current code impact.** The only one-byte discriminator
envelope in the tree is `crates/quota-router-core/src/node/mod.rs:67-79`, which
wraps **node payloads** (`[discriminator: u8][body: bincode(payload)]`) for
RFC-0871 gossip announces. It is unrelated to caveats and does not carry a
`Caveat`. So the ambiguity is real in the specification and inert in the code:
it becomes a wire bug only when someone implements RFC-0965's
`discriminator_byte` caveat envelope, which nothing does today. That is why the
variant could land now, and why the allocation is not urgent — but it is not
resolved, and an envelope implementer reading RFC-0965's table and A2's R10
would find two claimants for one byte.

**RESOLVED 2026-12-06 — the claim had no basis, and A2's R10 stands.** RFC-0871's
Phase 5 reads: "New caveat type `PaymentCaveat` (RFC-0965 reserved range
0x1A-0xCF)". It names the **range** and no byte. The `payment.rs:49` comment
turned that into "first slot", which is an inference the cited RFC does not
support. RFC-0957-A2's R10 is a normative allocation in an Accepted RFC, and it
governs. `0x1A` is allocated to `RevocationAuthority`, RFC-0965's table records
it, and both `payment.rs` comments are corrected to say the range rather than a
byte. **`PaymentCaveat` has no allocated byte at all**, which RFC-0965 now
records as a gap rather than closing — allocating one is a decision that document
does not make.

**What this blocked, and what it did not.** The **discriminator half is blocked**
on a decision that spans three Accepted RFCs — RFC-0957-A2 (which allocates
`0x1A`), RFC-0965 (whose table records neither `Payment` nor `0x1A`) and
RFC-0871 (whose Phase 5 the code cites for the claim). The options are: allocate
`RevocationAuthority` a different byte and record Payment's `0x1A` in the table;
or rule that Payment's code comment is wrong and give `0x1A` to
`RevocationAuthority`. **Either is a maintainer decision and neither is this
mission's to make.** The **variant half is not blocked**: the arm, its
`hex_id_32` serde form, its `canonical_ser` arm and its `CaveatName` mirror are
all independent of which envelope byte it eventually carries.

**Shipping the variant without an evaluator is safe, and that is worth stating.**
`crates/octo-cap-macaroon/src/caveat/evaluator.rs:284-286` defines
`CaveatRefusal::EvaluatorNotFound`, documented as "No evaluator is registered
under this key. **Fail-closed.**" So a `RevocationAuthority` caveat with no
registered evaluator refuses rather than passing — which is what makes it safe to
land the variant here and leave R3's evaluation to its own mission.

## Acceptance

- The `RevocationAuthority` variant exists and carries both fields.
- Its canonical encoding round-trips, and the hex arm does not reject the hex it
  produces.
- `tv_cf_23_hex_scan_reaches_the_final_caveat_variant` passes, which means the
  new arm's encoding is covered rather than merely declared.
- RFC-0965's discriminator table records `0x1A`, and the envelope comment's
  stale range is corrected to `[0x01, 0x1A]`. **Met** — after the contested
  claim was resolved against `payment.rs`'s inference; see finding 5.
- AC12 is checked. **Met.**

## References

- RFC-0957-A2 §3.3 (R9, R10), §5 (AC12), §10 Conditions 2 and 2a
- RFC-0965 — the capability extension format whose discriminator table is amended
