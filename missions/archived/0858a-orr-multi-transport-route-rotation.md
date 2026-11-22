# Mission: ORR Multi-Transport Paths and Route Rotation

## Status

Completed (19 tests: path builder, rotation, identity preservation, diversity)

## Amendment — 2026-11-22, after RFC-0858's twenty-first review round

**This mission was written against RFC-0858 v1.2.0. The text below is the record of that
work and is left as it was written.** One of its statements is no longer true against
RFC-0858 v1.21.0.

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

## RFC

RFC-0858: Onion Relay Routing (ORR) — §5, §9

## Summary

Implement multi-transport onion paths (Telegram → Matrix → QUIC → Bluetooth) and automatic route rotation for privacy preservation.

## Acceptance Criteria

- [x] Multi-transport onion paths: each hop can use different transport carrier
- [x] `TransportVector` struct (per RFC-0858 §5.2) with transport_type, domain_id, priority, bandwidth_class, censorship_score
- [x] Path construction: maximize transport diversity across hops
- [x] Carrier selection: prefer carriers with highest censorship resistance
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
