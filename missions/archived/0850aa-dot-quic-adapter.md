# 0850aa — QUIC Adapter Implementation

**RFC:** RFC-0850 §8.7 (QUIC Transport Profile)
**Status:** Implemented (30 tests: frame encoding, control protocol, GDP integration, replay protection, connection migration)
**Priority:** High
**Created:** 2026-05-30

## Amendment — 2026-11-26, after RFC-0858's acceptance

RFC-0850's amendments to the ORR integration points were **ratified on 2026-11-26**, and two of
them change what this mission says it built. The record is kept as a record of that work; the
corrections say what the ratified text now requires.

**The withdrawn protocol, prescribed and checked off.**

- **"Onion stream protocol (bidirectional, per-route, hop-indexed)"** — RFC-0850's normative
  stream table now carries its **Onion** row marked **withdrawn**: "ORR onion relay forwarding
  — **no per-route onion stream exists** (see §8.7.3); the onion travels as a carrier envelope
  on the **Envelope** stream", with "**1 carrier envelope per ORR message** (the onion is the
  carrier payload, verbatim)" and the direction column reading "**Per message**". The onion-hop
  frame the mission's framing line spells out — `[u32 frame_len][u16 type][u16 hop_index]
  [encrypted_layer]` — is the frame **§8.7.3 withdrew in v1.4.0**, because it carried only
  `encrypted_layer` plus a cleartext `hop_index`, with **no outer header and no hop record**,
  and a relay built to it could not read the `route_id`, the `hop_count` or the
  `protocol_version`, and could not verify the hop MAC. **The per-route bidirectional stream is
  wrong for ORR**, whose hops are all different peers.
  **The criterion is checked because the work was done**, and the work was done to a protocol
  the ratified RFC-0850 withdrew in v1.5.0 — the amendment that says, of the RFC's own task
  table, "an implementer working from this RFC's task table would build the withdrawn
  protocol". **RFC-0850's task 5.5 is now "Implement ORR carrier-envelope forwarding
  (per-message, per-hop)"**, and the envelope stream is the one that carries it.
- **The onion travels as the carrier payload, verbatim** — one carrier envelope per ORR
  message, addressed to the next hop's gateway id. **The mission's onion-stream framing line is
  withdrawn with the protocol it describes.**

**Three of the files the mission planned were never created.**

- The mission's file table lists three paths that **do not exist**:
  `crates/octo-adapter-quic/src/stream.rs`, `crates/octo-adapter-quic/src/session.rs` and
  `crates/octo-adapter-quic/src/control.rs`. The adapter crate has **one** source file,
  `crates/octo-adapter-quic/src/lib.rs`. The three paths are corrected below rather than left
  as claims about files that are not there.

**What this amendment does not do.** It does not change the mission's status, its criterion
checkboxes, or its text.

## Summary

Implement the QUIC platform adapter (`PlatformType::Quic = 0x0015`) using the `quinn` crate, per RFC-0850 §8.7. QUIC is the preferred native transport for gateway-to-gateway communication, offering 0-RTT, multiplexed streams, connection migration, and built-in TLS 1.3 encryption.

**Claimant:** @agent (Jcode)

## Acceptance Criteria

- [x] `PlatformType::Quic = 0x0015` added to domain registry
- [x] `QuicAdapter` struct implementing `PlatformAdapter` trait
- [x] Control stream protocol (capabilities, ping/pong, shutdown, key rotation)
- [x] Envelope stream framing (length-prefixed, unidirectional, raw binary)
- [x] Onion stream protocol (bidirectional, per-route, hop-indexed) — **withdrawn 2026-11-26**: RFC-0850's stream table's Onion row is marked withdrawn, and no per-route onion stream exists; the onion travels as a carrier envelope on the Envelope stream, one per ORR message. See the amendment above
- [x] Two-layer handshake: QUIC TLS 1.3 (required) + RFC-0853 overlay session (optional, mission-scoped only)
- [x] GDP integration (QUIC peer registration as `PlatformType::Quic`)
- [x] 0-RTT with replay protection (RFC-0853 §7)
- [x] Connection migration support (RFC 9000 §9)
- [x] `supports_raw_binary: true` in capabilities
- [x] Gateway configuration schema (listen_addr, tls_cert, max_streams, etc.)
- [x] 30 tests (connection, stream framing, control protocol, GDP, replay, migration)
- [x] cargo fmt + clippy clean

## Implementation Plan

### 1. Domain Registry
- Add `Quic = 0x0015` to `PlatformType` enum in `crates/octo-network/src/dot/domain.rs`
- Add `from_u16` match arm

### 2. Adapter Crate
- Create `crates/octo-adapter-quic/` with `quinn` dependency
- Implement `QuicConfig` (listen_addr, tls_cert, tls_key, max_streams, idle_timeout, 0-rtt)
- Implement `QuicAdapter` with connection pool, stream management

### 3. Stream Protocol
- Control stream (stream 0): framed `[u32 frame_len][u16 type][payload]`, `frame_len = 2 + payload.len()`
- Envelope streams: unidirectional, `[u32 frame_len][u16 type][raw_bytes]`, FIN after write
- Onion streams: bidirectional, `[u32 frame_len][u16 type][u16 hop_index][encrypted_layer]` — **withdrawn 2026-11-26** with the protocol it describes; see the amendment above
- All type fields are u16 for consistency

### 4. Session Layer
- QUIC TLS 1.3 handles transport-layer mutual authentication
- Overlay session (RFC-0853 §5) is OPTIONAL, only for mission-scoped operations
- If needed: X25519 ephemeral key exchange, HKDF-BLAKE3 session key, Ed25519 signed transcript
- 10-second timeout on overlay session establishment

### 5. GDP Integration
- Register QUIC gateways in GDP discovery state
- Bootstrap via seed list multiaddrs
- Liveness via control stream ping/pong

### 6. Tests
- Connection establishment (1-RTT)
- 0-RTT resumption
- Envelope send/receive (raw binary)
- Control stream protocol
- Stream multiplexing (no head-of-line blocking)
- Connection migration simulation
- Session key derivation
- Replay protection on 0-RTT data

## Dependencies

- `quinn` crate (QUIC implementation in Rust, includes `rustls`)
- RFC-0853 `ocrypt::session` (overlay session keys)
- RFC-0851 `gdp::discovery` (peer discovery)

## Files to Create/Modify

| File | Action |
|------|--------|
| `crates/octo-network/src/dot/domain.rs` | Add `Quic = 0x0015` |
| `crates/octo-adapter-quic/Cargo.toml` | New crate |
| `crates/octo-adapter-quic/src/lib.rs` | Adapter + config + tests |
| `crates/octo-adapter-quic/src/lib.rs` | Stream framing protocol, in the adapter's one source file — **corrected 2026-11-26**: the mission named `stream.rs`, which was never created |
| `crates/octo-adapter-quic/src/lib.rs` | Overlay session handshake, in the same file — **corrected 2026-11-26**: the mission named `session.rs`, which was never created |
| `crates/octo-adapter-quic/src/lib.rs` | Control stream protocol, in the same file — **corrected 2026-11-26**: the mission named `control.rs`, which was never created |
| `crates/octo-network/Cargo.toml` | Add `quic` feature gate |
