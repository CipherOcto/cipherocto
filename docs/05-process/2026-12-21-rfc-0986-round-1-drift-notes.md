---
title: "Round-1 Drift notes — RFC-0986"
status: note
created: 2026-12-21
authors:
  - CipherOcto Core Team
---

# Round-1 Drift notes — RFC-0986

**Date:** 2026-12-21
**Found by:** round 1 of the adversarial review of RFC-0986 v0.1.0
**Status of every item below:** open. None was edited in the round that found it.

Per BLUEPRINT §Adversarial Review Process: _"Drift is flagged, not edited. A Drift
finding becomes a mission or a note naming what must be fixed and where. The
round that found it does not edit the dependent document."_

RFC-0986 is Draft, so a mission in `missions/open/` is not admissible yet
(BLUEPRINT §Mission Lifecycle). These notes name what must be fixed and where
so a mission can be created when the governing RFC is accepted.

## D-1 — The test-census restatement overstates what the remaining 24 tests build

**Where.**

- `crates/quota-router-core/tests/marketplace_e2e.rs` module header: _"The
  remaining 24 build `OrderBook`, `Escrow` or `SlashingLedger` by hand"_
- `missions/deferred/marketplace-escrow-is-not-wired-into-the-marketplace-facade.md`
  §Consequence for the test suite (same claim).
- `docs/05-process/fix-records/2026-12-21-rfc-0986-marketplace-fund-custody.yaml`
  claims for the test header and mission: the same claim, measured only by
  absence of `Marketplace::` / `.cheapest(`.

**Why it is false.** The count 35/11/24 re-derives correctly, but
`order_side_classification` (`marketplace_e2e.rs:660-688`) constructs
`Order<AskSpec>` and asserts on `Side`; it contains none of `OrderBook`,
`Escrow` or `SlashingLedger`. A component scan of the 24 test bodies finds
`order_side_classification` as the only one with none of those three tokens.

**What must be fixed.** Change the header, the mission section and the fix
record claims to say the remaining 24 build the market components by hand
(`OrderBook`, `Escrow`, `SlashingLedger`, or `Order`/`Side`), or "23 build
`OrderBook`/`Escrow`/`SlashingLedger`; one checks `Side` classification"; and
strengthen the measurement to check construction rather than only absence of
facade calls.

## D-2 — Landed slashing arithmetic uses `f64` while RFC-0900 and RFC-0986 require integer micro-percent

**Where.** `crates/quota-router-core/src/marketplace/slashing.rs` (`ProviderStake`,
`SlashingRules`, `slash`, `slash_with_pct`, `penalty_for_offense`),
`crates/quota-router-storage/src/slash_store.rs`.

**Why it is false.** RFC-0900 §Slash Ledger Substrate defines storage
`cumulative_loss_pct_micro: u64` and in-memory `cumulative_loss_pct_micro`;
the landed `SlashLedgerRow` stores `cumulative_loss_pct_micro: u64`, but the
in-memory `ProviderStake` carries `cumulative_loss_pct: f64` and the slash
helpers compute in `f64`. RFC-0986 §Amount and Economic Rules prohibits
floating-point arithmetic on the value path and specifies the integer
micro-percent recurrence and rounding rule.

**What must be fixed.** A follow-on mission must migrate `ProviderStake` and
the slash helpers to integer micro-percent per RFC-0900 §Slash Ledger Substrate
and RFC-0986 §Amount and Economic Rules. RFC-0986 §Key Files to Modify now flags
the landed `f64` arithmetic for replacement; the source itself was not edited
in this round.

## D-3 — Unnamed "governance RFC" references in two Accepted RFCs

**Where.** `rfcs/accepted/economics/0105-v35-payment-caveat-asset-generality.md:532`
("the cipherocto governance RFC"),
`rfcs/accepted/networking/0855p-b-coordinator-lifecycle.md:623`
("requires governance RFC (F2)"), and
`rfcs/accepted/networking/0855p-b-coordinator-lifecycle.md:879`, the heading
`### F5 spec (governance RFC)`.

**Why it is a finding.** These are the same defect class as the RFC-0986
round-1 finding that "the governance RFC" had no number: an accepted document
refers to a governance authority without naming the RFC. Both files are
Accepted and outside this round's edit scope; the sibling sweep is recorded,
not edited.

**What must be fixed.** When either Accepted RFC is next amended, replace the
unnamed governance reference with the RFC number(s) that govern the decision
(RFC-0013 for the governance substrate and RFC-0968 for the active-set quorum
proof, where applicable).
