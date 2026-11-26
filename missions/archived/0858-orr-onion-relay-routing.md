# Mission: ORR Onion Relay Routing

> **SUPERSEDED by mission `0858b-layered-onion-cryptographic-remediation`** (Open, 2026-11-26).
> Canonical execution plan: `missions/open/0858b-layered-onion-cryptographic-remediation.md`.
>
> **Why this record is superseded rather than merely closed.** This mission implemented the
> protocol **as RFC-0858 stood when it was a draft**. RFC-0858 was **Accepted** on 2026-11-26
> after ninety-eight rounds of adversarial review, and the accepted specification is **not**
> what the shipped code implements: RFC-0858's own §Adversary Analysis records that "In the
> CODE today: none of these is implemented". The criteria below are therefore checked against
> a superseded draft, and two of them are false of the protocol as accepted — the amendment
> below already withdrew them. **The record is kept as a record of that work**; it is not a
> statement that the accepted protocol is implemented.

## Status

Implemented (6 files, 30 tests) — **against the draft this mission was written to**.
Superseded by mission `0858b`; see the banner above.

## Amendment — 2026-11-22, after RFC-0858's twenty-first review round

**This mission was written against RFC-0858 v1.2.0 and against the code as it stood then.
The text below is the record of that work and is left as it was written.** Seven of its
statements are no longer true against RFC-0858 as it stood after its twenty-first review
round, and they are corrected here, because
a record that asserts a security property the protocol does not provide is worse than no
record at all.

**The two that assert security properties the protocol does not have.**

- **"Forward secrecy via ephemeral X25519 keys per session"** is **withdrawn**. RFC-0858 has
  **no forward secrecy against a relay's key compromise**: the hop agreement is
  **ephemeral-static** — the source contributes a fresh ephemeral per message and the relay
  contributes its **static** long-term key — so a relay's static key compromise exposes that
  relay's **past and future** hop layers (RFC-0858 §3.3, §What This Protocol Does Not Do
  item 1). The same false claim was withdrawn from RFC-0853 in v1.2.0, and the remedy is
  RFC-0858's F9.
- **"Cover traffic generation with configurable ratio (default 20%), indistinguishable from
  real traffic"** is **withdrawn**. RFC-0858's cover traffic is a **rate** with **no timing
  model** and **no volume equality**, it is **off by default**, and it **does not resist
  traffic analysis** (RFC-0858 §6.2, §6.3, §What This Protocol Does Not Do item 3).

**The three that state rules the protocol has changed.**

- **"Session key derivation: X25519 → HKDF-BLAKE3(secret, salt="ocrypt:onion:v1",
  info=hop_index||route_id) per RFC-0853 §10"** names the **`v1` domains**, which RFC-0858
  §4.1 **forbids by name** — "the `"orr:*"` domains and the `"ocrypt:onion:v1"` /
  `"ocrypt:nonce:v1"` domains MUST NOT be used by ORR" — and an info string with **no
  `message_id`**. The canonical derivation is the **`v2`** family with the `message_id` in
  every info string (RFC-0858 §4.1).
- **"Replay protection: (route_id, sequence, logical_timestamp) in DOT envelope
  authenticated data"** is **not** RFC-0858's replay protection. That is the **keyed**
  `message_id` (§10.1), the **`freshness_witness`** in the cleartext outer header, the
  relay's **high-water mark** and the destination's **duplicate set** (§10.2). RFC-0858 also
  **withdrew** the peer-side recomputation rule in v1.4.3.
- **"Each relay knows ONLY: previous hop, next hop, local relay instructions"** is **false**:
  RFC-0858 §2.3 states that a relay does **not** learn the previous hop's gateway id — §2.7.2's
  hop record carries **no previous-hop field** — and that a relay also observes the **source's
  per-route message ordering** through the cleartext `freshness_witness`, which RFC-0858
  v1.12.0 added to its list of public facts.

**The two that overstate the implementation.**

- **"`OrrError` enum with all error variants (per RFC §2.4)"** — the shipped enum carries
  **ten** of RFC-0858's **twenty-three** variants. The thirteen missing ones are listed in
  `missions/open/0858b-layered-onion-cryptographic-remediation.md`, and the code is not
  conformant.
- **"Replay protection"** and **"Cover traffic generation"** were implemented against the
  pre-v1.2.0 rules; the deferred remediation mission carries what the shipped code must
  change.

**What this amendment does not do.** It does not change the mission's status, its criterion
checkboxes, or its text. It records that the record is a record **of that revision**, and
that the protocol it describes moved.

## RFC

RFC-0858: Onion Relay Routing (ORR)

## Summary

Implement privacy-preserving onion routing with layered encryption (ChaCha20-Poly1305), X25519 session key derivation, multi-hop route construction, cover traffic generation, and replay protection.

## Acceptance Criteria

- [x] `OnionRoute` with route_id, mission_id, route_epoch, construction_timestamp, hop_count, entry_gateway, exit_gateway, layered_route_root, flags
- [x] `OnionHop` with hop_index, relay_gateway, transport_vector_root, encrypted_next_hop, hop_mac, ephemeral_public_key, encrypted_payload_fragment
- [x] Layered encryption: payload → encrypt for exit → wrap for intermediate → wrap for entry
- [x] Session key derivation: X25519 → HKDF-BLAKE3(secret, salt="ocrypt:onion:v1", info=hop_index||route_id) per RFC-0853 §10
- [x] Forward secrecy via ephemeral X25519 keys per session
- [x] Layer peeling: each relay decrypts one layer, sees next hop only — **corrected 2026-11-26**: in the shipped code the **exit sees the payload**, not the next hop, because there is no destination layer; that is defect C4 of mission `0858b`
- [x] Cover traffic generation with configurable ratio (default 20%), indistinguishable from real traffic
- [x] Replay protection: (route_id, sequence, logical_timestamp) in DOT envelope authenticated data
- [x] RFC-0008 execution class mapping table
- [x] `OrrError` enum with all error variants (per RFC §2.4)
- [x] Unit tests: 20+ tests covering encryption round-trip, layer peeling, forward secrecy, nonce derivation, error paths — **the "forward secrecy" mention is withdrawn with the claim above**: the protocol has none (§3.3), so a test of that name cannot be a test of that property
- [x] `cargo fmt -- --check` passes
- [x] `cargo test -p octo-network --lib` passes

## Claimant

@agent (Jcode)

## Location

`crates/octo-network/src/orr/`

## Complexity

Very High

## Prerequisites

- Mission 0850: DOT Core Envelope and Native P2P
- Mission 0853: OCrypt Overlay Cryptography
- Mission 0856: DRS Deterministic Route Selection

## Implementation Notes

- See `docs/07-developers/networking-implementation-guide.md` for concrete Rust code
- Each relay knows ONLY: previous hop, next hop, local relay instructions — **corrected
  2026-11-22**: a relay does NOT learn the previous hop's gateway id, and it does observe the
  source's per-route message counter (RFC-0858 §2.3)
- Route construction via DRS (RFC-0856) for deterministic path selection
- Multi-transport paths: Telegram → Matrix → QUIC → Bluetooth
- Cover traffic is indistinguishable from real traffic — **withdrawn 2026-11-22**: the
  cover traffic is a rate with no timing model, off by default, and it does not resist
  traffic analysis (RFC-0858 §6.2, §6.3)

## Reference

- RFC-0858: Onion Relay Routing (§4, §5, §6, §7, §10)
- `docs/07-developers/networking-implementation-guide.md` (Module Tree)
