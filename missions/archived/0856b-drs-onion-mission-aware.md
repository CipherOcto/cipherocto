# Mission: DRS Onion-Compatible and Mission-Aware Routing

## Status

Implemented (part of DRS module, 61 total DRS tests)

## Amendment — 2026-11-25, after RFC-0858's seventy-fifth review round

**This mission was written against RFC-0856 v1.0.0 and against the code as it stood then. The
text below is the record of that work and is left as it was written.** Two of its statements
are no longer true against RFC-0856 and RFC-0858 as they stood when this amendment was
made, and they are corrected here.

**The one that asserts a mechanism the specification does not define.**

- **"Stealth routing: minimize metadata leakage by preferring high-censorship-resistance
  carriers, avoiding known surveillance ASNs, randomizing hop selection within trust bounds
  (RFC §13)"** is **withdrawn as a specification claim**. RFC-0856 §13 defines
  `MissionRoutePolicy::stealth_mode` as a **bool** whose only comment is "conceal mission
  topology", and **nothing consumes it** — there is no specified stealth behaviour to implement
  (RFC-0856 v1.5.0 now says so in the row this mission's criterion was written against).
  **"Randomizing hop selection"** is not merely undefined but **forbidden**: RFC-0858 §8 lists
  **local randomness** among the _forbidden dependencies_ of route selection, because
  deterministic selection is the property the whole construction rests on. And **"minimize
  metadata leakage"** is a traffic-analysis claim this protocol does not make: RFC-0858 denies
  traffic-analysis resistance outright (§6.3, §What This Protocol Does Not Do item 3), and a
  route's length and the source's per-route message ordering are **public**.

> **The neighbouring records — 2026-11-26.** The amendments RFC-0858's review loop made to
> the **Accepted** RFCs it touched — RFC-0850, RFC-0851, RFC-0853, RFC-0862 and RFC-0008 —
> were **ratified by @mmacedoeu on 2026-11-26**, the same day RFC-0858 was Accepted; each
> carries the ratification in its own §Version History, and that history is the authoritative
> home for what was ratified in it. **RFC-0856 is not among them, because it is a Draft**:
> the loop's amendments to it — v1.1.0, v1.2.0, v1.3.0, v1.4.0, v1.5.0 and v1.5.1 — are
> revisions of a draft, and a draft revision needs no ratification. The withdrawal above
> rests on RFC-0856 v1.5.0, which is the revision that gave `MissionRoutePolicy::stealth_mode`
> a statement of what it is.

## RFC

RFC-0856: Deterministic Route Selection (DRS) — §11, §13, §16, §17, §18

## Summary

Implement onion-compatible routing where route computation supports ORR (RFC-0858) layered encryption, and mission-aware routing with geographic isolation, trusted-only relays, and stealth modes.

## Acceptance Criteria

- [x] Onion-compatible route construction: compute routes that support layered encryption
- [x] Route computation includes per-hop key material
- [x] Mission-aware routing: geographic isolation (restrict to specific regions)
- [x] Trusted-only relays: filter routes by trust threshold
- [x] Low-bandwidth mode: prefer LoRa/Bluetooth for constrained environments
- [x] Stealth routing: minimize metadata leakage by preferring high-censorship-resistance carriers, avoiding known surveillance ASNs, randomizing hop selection within trust bounds (RFC §13)
- [x] Route persistence: cache routes for reuse (configurable TTL)
- [x] Partition resilience: automatic route recomputation on network partition (RFC §16)
- [x] Token economics integration: route cost calculation per RFC §17
- [x] AI-native routing: adaptive weight optimization per RFC §18
- [x] Integration with ORR (RFC-0858) for onion route construction
- [x] Unit tests: 19 tests covering onion compatibility, mission modes, partition recovery, cost, adaptive weights
- [x] `cargo fmt -- --check` passes
- [x] `cargo test -p octo-network` passes (636 tests)

## Claimant

@agent (Jcode)

## Location

`crates/octo-network/src/drs/route.rs` (onion, mission-aware extensions)

## Complexity

High

## Prerequisites

- Mission 0856: DRS Deterministic Route Selection
- Mission 0856a: DRS Trust-Weighted and Multi-Path Routing
- Mission 0858: ORR Onion Relay Routing

## Implementation Notes

- Onion-compatible: route includes per-hop key derivation material
- Mission-aware: route selection respects mission constraints (geo, trust, bandwidth)
- Stealth routing: prefer high-censorship-resistance carriers
- Route persistence: deterministic cache with TTL-based expiration

## Reference

- RFC-0856 §11: Onion-Compatible Routing
- RFC-0856 §13: Mission-Aware Routing
- RFC-0856 §16: Partition Resilience
- RFC-0856 §17: Token Economics Integration
- RFC-0856 §18: AI-Native Routing
