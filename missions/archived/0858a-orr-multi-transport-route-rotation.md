# Mission: ORR Multi-Transport Paths and Route Rotation

> **SUPERSEDED by mission `0858b-layered-onion-cryptographic-remediation`** (Open, 2026-11-26).
> Canonical execution plan: `missions/open/0858b-layered-onion-cryptographic-remediation.md`.
>
> **Why this record is superseded rather than merely closed.** This mission implemented
> multi-transport onion paths and route rotation **as RFC-0858 stood when it was a draft**.
> RFC-0858 was **Accepted** on 2026-11-26 after ninety-eight rounds of adversarial review, and
> the accepted specification is **not** what the shipped code implements. The criteria below
> are therefore checked against a superseded draft, and one of them asserted a property the
> protocol does not have — the amendment below withdrew it. **The record is kept as a record of
> that work**; it is not a statement that the accepted protocol is implemented. The
> multi-transport path builder and the route rotation that §5 and §9 specify are carried into
> the successor mission's Phase 2.

## Status

Completed (19 tests: path builder, rotation, identity preservation, diversity) — **against the
draft this mission was written to**. Superseded by mission `0858b`; see the banner above.

## Amendment — 2026-11-22, after RFC-0858's twenty-first review round

**This mission was written against RFC-0858 v1.2.0. The text below is the record of that
work and is left as it was written.** One of its statements is no longer true against
RFC-0858 as it stood after its twenty-first review round.

- **"Route rotation prevents long-term traffic analysis"** is **withdrawn**. RFC-0858 does
  not claim that rotation defeats traffic analysis. The protocol's traffic-analysis attacks
  are **stated, not mitigated** (§Security Considerations → Traffic Analysis: timing
  correlation, size analysis, volume analysis, per-route message volume, and destination
  identification from the header), the envelope's length is a function of the hop count
  (§2.7.5), and — for the part rotation touches — **deterministic route selection is itself
  an unlinkability cost** (RFC-0858 §2.3, assumption A13): the hop list is a deterministic
  function of the route's inputs, so anyone who knows the source and destination identities
  can compute the relay set for a (source, destination, epoch) triple. Rotation re-keys the
  route (§9) and re-derives every value from the new route id; that is what it does, and it
  is not a traffic-analysis defence.

**What this amendment does not do.** It does not change the mission's status, its criterion
checkboxes, or its text.

## Amendment — 2026-11-26, after RFC-0858's acceptance

RFC-0858 was **Accepted** on 2026-11-26 after ninety-eight rounds of adversarial review. Three
more of this mission's statements are not true of the accepted RFC, and they are corrected here.

- **"Multi-transport onion paths (Telegram → Matrix → QUIC → Bluetooth)"** names a path the RFC
  **forbids**. RFC-0858 §5.1's illustrative path used a fourth hop of "Bluetooth Mesh", and the
  RFC corrected it: RFC-0850's platform table gives Bluetooth a 244-byte ceiling and RFC-0850
  §8.5 gives BLE 244, both below the 1342-byte threshold at the minimum permitted route of two
  hops (§2.7.7), so **Bluetooth is excluded from every onion route**. The RFC's own example now
  ends in **Signal** (65536 bytes), with its four carriers still distinct.
- **"Path construction: maximize transport diversity across hops"** states a MUST the RFC
  **withdrew**. §5.1 says onion paths **SHOULD** spread across the five diversity dimensions of
  §8's table, and says diversity is a **target, not a guarantee**; the only normative requirement
  is the source's own `min_transport_diversity` threshold, which **defaults to 0**.
- **"Carrier selection: prefer carriers with highest censorship resistance"** is not a selection
  rule the RFC specifies. §8's five diversity dimensions are transport type, geographic, trust
  source, organizational and temporal — censorship resistance is **not among them** — and
  `censorship_score` is a **source-local** value with **no published provenance** (§5.2.1).
  **The same claim was withdrawn from mission 0856b**, for the same reason.

## RFC

RFC-0858: Onion Relay Routing (ORR) — §5, §9

## Summary

Implement multi-transport onion paths (Telegram → Matrix → QUIC → Signal) and automatic route rotation for privacy preservation. — **corrected 2026-11-26**: the path's fourth hop was Bluetooth, a carrier RFC-0858 §5.1 excludes from every onion route; see the amendment above

## Acceptance Criteria

- [x] Multi-transport onion paths: each hop can use different transport carrier
- [x] `TransportVector` struct (per RFC-0858 §5.2) with transport_type, domain_id, priority, bandwidth_class, censorship_score
- [x] Path construction: maximize transport diversity across hops — **corrected 2026-11-26**: diversity is a **SHOULD**, not a MUST, and a **target, not a guarantee** (§5.1)
- [x] Carrier selection: prefer carriers with highest censorship resistance — **corrected 2026-11-26**: this is not a rule the accepted RFC specifies; see the amendment above
- [x] Route rotation: periodic path changes (configurable interval)
- [x] Rotation trigger: time-based or suspicion-based (per RFC-0858 §9)
- [x] Seamless rotation: new route established before old route terminated (dual-route handshake)
- [x] Identity preservation: same peer_id across route changes
- [x] Integration with DRS (RFC-0856) for path computation
- [x] Unit tests: 10+ tests covering multi-transport paths, rotation triggers, identity preservation
- [x] `cargo fmt -- --check` passes
- [x] `cargo test -p octo-network` passes

## Claimant

@agent (Jcode)

## Location

`crates/octo-network/src/orr/route.rs` (multi-transport, rotation)

## Complexity

High

## Prerequisites

- Mission 0858: ORR Onion Relay Routing
- Mission 0856: DRS Deterministic Route Selection

## Implementation Notes

- Multi-transport: each hop selects a different carrier type when possible
- Route rotation prevents long-term traffic analysis
- Rotation is seamless: new route established before old one terminates
- Identity preservation: peer_id is constant, only transport changes

## Reference

- RFC-0858 §5: Multi-Transport Onion Paths
- RFC-0858 §9: Route Rotation
