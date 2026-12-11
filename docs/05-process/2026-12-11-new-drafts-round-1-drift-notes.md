---
title: "Round-1 Drift notes — RFC-0979, RFC-0983, RFC-0984, RFC-0985"
status: note
created: 2026-12-11
authors:
  - CipherOcto Core Team
---

# Round-1 Drift notes — the four new Drafts

**Date:** 2026-12-11
**Found by:** round 1 of the adversarial review of RFC-0985 v0.1.0, RFC-0984 v0.2.0,
RFC-0979 v0.18.0 and RFC-0983 v0.1.0
**Status of every item below:** open. None was edited in the round that found it.

Per BLUEPRINT §Adversarial Review Process: _"Drift is flagged, not edited. A Drift
finding becomes a mission or a note naming what must be fixed and where. The
round that found it does not edit the dependent document."_

## Why these are notes and not missions

BLUEPRINT §Mission Lifecycle admits a mission to `missions/open/` only on the
trigger **"RFC Accepted, no claimant"**. All four documents under review are
**Draft**, so a mission in `missions/open/` would violate the lifecycle. The note
is the form BLUEPRINT allows for a Drift finding that cannot yet be a mission.
Each item below names what must be fixed and where, so a mission can be created
when the governing RFC is accepted.

## D-1 — RFC-0983 states twice that `revoked_at`'s unit is undefined

**Where.** `rfcs/draft/networking/0983-authorized-writes-to-a-did-document.md`

- §Security Considerations: _"`revoked_at`'s unit remains undefined, and RFC-0979's Q2 records it. A verifier MUST NOT conclude from a document that a signature was valid when it was made."_
- §Future Work: _"**The unit of `revoked_at`.** RFC-0979's Q2. Until an RFC defines it, a document says whether a key is revoked and never when."_

**Why it is false now.** RFC-0985 §C8 defines the unit as an **epoch index**,
refuses `RESERVED_EPOCH` as a value, and RFC-0979's Q2 was rewritten to answer
it. The code has landed: `revoked_at` is an epoch index
(`17723a1af`), `VerificationMethod` carries
`derivation: Option<OperationalKeyProvenance>`, and `signature_validity()` returns
a three-valued `SignatureValidity` including `Undecidable`.

**What must be fixed.** Both passages, plus RFC-0983's §Related RFCs, which
never cites RFC-0985 or RFC-0984 at all.

**Note on the classification.** RFC-0983 is one of the four documents this round
reviewed, so by BLUEPRINT's own definition — _"a substantive-class falsehood
located **outside** the RFC"_ — this is arguably Substantive rather than Drift.
The reviewing lens classified it Drift because the falsehood is a consequence of
a decision made in RFC-0985, and propagating that decision into RFC-0983 is not
this round's call. **Round 2 should settle the classification.** If it is
Substantive, the fix is two paragraphs and a Related RFCs row.

## D-2 — RFC-0983 §Future Work assigns E4 to mission 0010's third scope item

**Where.** `rfcs/draft/networking/0983-authorized-writes-to-a-did-document.md`
§Future Work, and §W7's E4 paragraph.

**What it says.** _"Closing E4 is a retention decision, which is mission
`0010-verification-relationships-and-key-rotation`'s third scope item and not
this RFC's."_

**Why it is wrong.** RFC-0979 v0.16.0 withdrew exactly this deferral, on the
ground that naming a mission as the carrier of an unspecified mechanism "reads
like a plan and is not one". RFC-0984 now specifies the retention seam that
closes E4 — `EpochRetentionPolicy`, the four canonical policies, and
`RetentionGap::EvictedEpochReuse` — so E4's closure has a named home and it is
not mission 0010's third scope item.

**What must be fixed.** The E4 paragraph in §W7 and the §Future Work bullet.
Neither should name mission 0010 as the carrier.

## D-3 — RFC-0984 restates the "every precedent refuses" overclaim

**Where.** `rfcs/draft/networking/0984-the-epoch-retention-policy-seam.md`
§Open Questions Q1 rationale:

> _"a default is a choice made on a reader's behalf by whoever wrote the
> fallback, and every precedent RFC-0985 surveyed refuses rather than defaults."_

**Why it is wrong.** RFC-0985 §C11.1 withdrew this claim in v0.2.0. The survey
records the opposite for the default question: Cosmos SDK's genesis is four
functions per module — `DefaultGenesis`, `ValidateGenesis`, `InitGenesis`,
`ExportGenesis` — so a module **does** ship a default genesis. The precedents
refuse a **privileged write from a non-authority**, which is a different claim.

**What must be fixed.** The sentence, which should cite RFC-0985 §C11.1's
corrected reasoning rather than restating the withdrawn one.

**Note on the classification.** RFC-0984 is also under review this round, so
this is arguably Substantive. Same reasoning as D-1; round 2 should settle it.

## D-4 — RFC-0985's `PayloadKind` band contradicts both sources it cites

**Where.** `rfcs/draft/networking/0985-the-configuration-carrier.md`, §C4, the
sentence after the `ProposalPayload` code block:

> _"The band layout follows `octo-scope::ScopeKind` and RFC-0984's
> `EpochRetentionPolicyId`: canonical `0x0001..=0x00FF` allocated by RFC,
> extension `0x0100..=0xFFFF` a third party's."_

**Why it is wrong.** Neither source has that canonical band. Both reserve
`0x0005..=0x00FF`:

- `octo-scope::ScopeKind` — `is_canonical` is `0x0001..=0x0004`
  (`crates/octo-scope/src/lib.rs:71-72`), `is_reserved` is everything that is
  neither canonical nor extension (`:83-84`), and `FIRST_EXTENSION` is `0x0100`
  (`:67`).
- RFC-0984 §R1 — _"canonical `0x0001..=0x0004`, reserved `0x0005..=0x00FF`,
  extension `0x0100..=0xFFFF`"_.

So the sentence says the layout follows two sources and then states a third
layout. A reader implementing from RFC-0985 alone would allocate `0x0005` as
canonical, which both sources reserve.

**What must be fixed.** The sentence. RFC-0985 does not have to follow either
source — it may allocate its own band — but it must not claim to follow a band
that neither source has.

**Note on the classification.** This falsehood is **inside** RFC-0985, a document
this round reviewed, so by BLUEPRINT's definition it is Substantive and not
Drift. It is recorded here rather than fixed because the round-1 lens classified
it Drift and the instruction for this round is to flag Drift rather than edit.
**Round 2 should reclassify it and fix it.**

## Items closed in the round that found them

These were classified Drift in round 1 and were **fixed**, because the fix
belonged to a Substantive finding being closed in the same pass:

| Item                                                                            | Closed by                                                         |
| ------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| RFC-0985 §C8.2's "bounded real-time window"                                     | §C8.2's correction, in the C-1 pass                               |
| RFC-0985's "params are keyed by `ChainId`"                                      | §Implicit Assumptions' corrected genesis-agreement row, this pass |
| The two source comments carrying C-1 (`operational_key.rs`, `rich_document.rs`) | the C-1 code change                                               |
| RFC-0984's Motivation-table `ScopeKind` band                                    | §Motivation's corrected row, this pass                            |
| RFC-0984's G5 default and §Implicit Assumptions readiness claim                 | the C-7 sweep, this pass                                          |
| RFC-0984's three sections citing Q2 as open                                     | the C-7 sweep, this pass                                          |

## What a round-2 reviewer should check

1. Whether D-1, D-3 and D-4 are Drift or Substantive. All three sit in documents
   this round reviewed, and BLUEPRINT's definition of Drift requires the
   falsehood to be **outside** the RFC under review.
2. Whether RFC-0983 cites RFC-0984 and RFC-0985 anywhere. It does not.
3. Whether RFC-0985's §C4 `PayloadKind` band and RFC-0984's §R1 band agree after
   D-4 is fixed.
