# Mission: 0855p-b — Stake-weighted quadratic-cost voting

## Status

Open (2026-06-16) — post-launch

## RFC

RFC-0855p-b (Networking): Coordinator Lifecycle — §"Future Work"

## Summary

Voting weight is `sqrt(stake) * cosigners`, where `cosigners` is the count of cross-signers on the candidate's `CoordinatorRecord` (a measure of social trust). This dampens the influence of large stakeholders (quadratic cost) while still rewarding stake and trust. The election algorithm is per governance model (e.g., DAO uses this, Centralized uses designator).

## Design

- `voting_weight = sqrt(stake) * cosigners`
- `stake`: the candidate's OCTO-O stake in the mission (per RFC-0855 §13 "Token Economics Integration")
- `cosigners`: the count of distinct `CosignEnvelope` signatures on the candidate's `CoordinatorRecord` (excluding the candidate's own self-attestation)
- The square root dampens the influence of large stakeholders: a candidate with 4× the stake has only 2× the voting weight, not 4×. This prevents plutocracy.
- The `cosigners` multiplier rewards social trust: a candidate endorsed by 10 other coordinators has 10× the weight of an unendorsed candidate, all else equal.
- For Centralized governance: voting weight is irrelevant; the designator picks. Quadratic-cost voting is only for DAO and Federated models.

## Acceptance Criteria

- [ ] `voting_weight = sqrt(stake) * cosigners` formula in `crates/octo-network/src/mon/quadratic.rs`
- [ ] `cosigners` count from `CoordinatorRecord::cosignatures` field
- [ ] Used for DAO and Federated governance models
- [ ] Centralized governance: ignores voting weight
- [ ] Unit tests: weight calculation, model-specific application
- [ ] Documentation: why quadratic (anti-plutocracy), why cosigners (anti-Sybil)
- [ ] Documentation: comparison with linear voting and pure quadratic voting

### Implementation Guide

Reference: `crates/octo-network/src/mon/quadratic.rs` (new).

### Type Coverage

| RFC-0855p-b Type                                  | Implemented By |
| ------------------------------------------------- | -------------- |
| `voting_weight = sqrt(stake) * cosigners` formula | This mission   |
| `crates/octo-network/src/mon/quadratic.rs`        | This mission   |
| Per-governance-model weight application           | This mission   |

### Symbol disambiguation

`voting_weight` here is the **coordinator-election** weight owned by
`octo-network`. It is a distinct symbol from the **governance-tally**
`voting_weight` that RFC-0013 declares as a frozen Layer A pure
function of `octo-governance-core`. The two have different signatures
and different callers, and live in different crates, so they never
collide at compile time. This mission does not redefine, override, or
substitute the RFC-0013 symbol, and RFC-0013 owns its definition.
Any future refactor that unifies the two must go through RFC-0013.

## Dependencies

Depends on:

- RFC-0855 §13 (Token Economics Integration) being Accepted
- RFC-0855p-b status: Accepted

## Claimant

(none — Open mission)

## Pull Request

(none — Open mission)

## Location

`crates/octo-network/src/mon/quadratic.rs` (new).

## Complexity

Low (~150 lines; weight formula, model-specific application).

## Prerequisites

- RFC-0855 §13 status: Accepted

## Notes

### Why quadratic?

Quadratic voting is a well-known anti-plutocracy mechanism. A 4× stake gives 2× weight, not 4×. This prevents the largest stakeholders from dominating the election.

### Why `* cosigners`?

Cosignatures are a measure of social trust. A candidate endorsed by 10 other coordinators is more trusted than an unendorsed candidate. The multiplier rewards social trust without requiring formal reputation systems.

## Mitigates

D-CL-4 (plutocracy in election); D-CL-5 (Sybil in election)

## Deadline

Post-launch

## Update 2026-12-07 — four defects fixed, one acceptance criterion unmet

`mon::quadratic::elect` is **unwired**: it is re-exported from `mon/mod.rs` and
reached only from its own inline tests. That made the fixes below free of blast
radius, which is why they were made rather than filed.

### Fixed

1. **Centralized fabricated a winner from slice order.** `elect` returned
   `candidates[0]` with `voting_weight: 0`, and a comment conceding "The actual
   choice is external; this module just respects the contract." Two replicas
   given the same candidates in a different order elected different
   coordinators. Both this mission ("Centralized uses designator") and the F4
   spec say the designator picks, and `elect` receives no designator — so it
   now refuses with `ElectError::DesignatorRequired`. The reported
   `voting_weight: 0` went with it, which was indistinguishable from a measured
   zero.

2. **An all-zero tally was decided by byte order.** A candidate with no
   cosigners has weight zero whatever its stake, so a set where every candidate
   is unendorsed had no signal, and the lexicographic tie-break picked the
   winner. Now refused with `ElectError::NoWeightCast` — the same reasoning
   `octo_coordinator_types::weighted` already applies to an all-zero tally.

3. **Duplicate candidates were resolved by position.** Two rows for one pubkey
   silently produced a winner depending on which row the loop saw first. Now
   refused with `ElectError::DuplicateCandidate`. This is the same class as the
   `StakeEntry` repeated-coordinator ambiguity that RFC-0855p-b v1.4 removed
   from the coordinator substrate.

4. **The saturating multiply was unreachable.** `isqrt(u64::MAX) * u32::MAX` is
   `(2^32 - 1)^2`, below `u64::MAX`, so `.min(u64::MAX)` never fired. A
   saturating total silently changes which candidate wins, so it is replaced by
   a stated bound and a test at the maximum.

`elect` now returns `Result<ElectionResult, ElectError>` rather than
`Option`, because the old signature could not distinguish "no candidates" from
"this model does not elect by weight". Order-independence is pinned by a test.

### Still unmet: `cosigners` is caller-supplied and unverified

The acceptance criterion "`cosigners` count from `CoordinatorRecord::cosignatures`
field" is **not** met, and there is no `cosignatures` field anywhere in the tree
— `CoordinatorCandidate.cosigners` is a `u32` the caller supplies and nothing
checks it. The anti-Sybil property the multiplier exists to provide therefore
rests on the caller computing the count honestly. Adding the field is a change
to `CoordinatorRecord`, which is a different type in a different RFC, so it is
left here rather than invented.

### Also noted, not changed

- `CoordinatorCandidate.pubkey` is a `String`, and the tie-break is string
  ordering. It is deterministic for a canonical encoding, but a fixed-width id
  is the stronger shape and is what the rest of the tree uses.
- `voting_weight` matches **exhaustively** on `octo-governance-core`'s closed
  `GovernanceModel`. That is the remaining blocker for collapsing the two
  governance-model types; see mission
  `governance-model-enums-diverge-from-rfc-0855`.
