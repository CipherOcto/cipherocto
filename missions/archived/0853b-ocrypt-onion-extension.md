# Mission: OCrypt Onion Relay Extension

## Status

Implemented (13 tests: per-hop encryption, relay isolation, nonce uniqueness, **forward secrecy — withdrawn**, AAD binding)

## Amendment — 2026-11-25, after RFC-0858's seventy-fourth review round

**This mission was written against RFC-0853 v1.1.0 and against the code as it stood then. The
text below is the record of that work and is left as it was written.** Three of its statements
are no longer true against RFC-0858 as it stood when this amendment was made, and they
are corrected here,
because a record that asserts a security property the protocol does not provide is worse than no
record at all.

**The one that asserts a security property the protocol does not have.**

- **"Forward secrecy: compromise of one relay doesn't expose full route"** is **withdrawn**.
  RFC-0853 §10's Onion Relay Extension — the extension this mission implements — has **no**
  forward secrecy against a relay's key compromise: the hop agreement is **ephemeral-static**,
  so a relay's static key compromise exposes that relay's **past and future** hop layers
  (RFC-0858 §3.3, §What This Protocol Does Not Do item 1). RFC-0853 v1.2.0 withdrew the same
  claim from §10, and the remedy is RFC-0858's F9. The status line's "forward secrecy" among
  the thirteen tests is withdrawn with it.

**The two that state rules the protocol has changed.**

- **"Relay knowledge isolation: each relay knows only previous/next hop"** is **false in both
  directions**. A relay does **not** learn the previous hop's gateway id — §2.7.2's hop record
  carries no previous-hop field (RFC-0858's correction of round 20) — and it **does** observe
  the source's per-route message **ordering** through the cleartext `freshness_witness`, which
  is a public fact (RFC-0858 §2.3, A10, and RFC-0853 v1.4.0's completion of the public-facts
  list).
- **The `Location` line names `crates/octo-network/src/ocrypt/onion.rs`**, which RFC-0858's
  §Key Files to Modify requires to be **removed**: it is a dead, incompatible parallel onion
  implementation with **zero** call sites, using the forbidden `"ocrypt:onion:v1"` and
  `"ocrypt:nonce:v1"` domains that RFC-0858 §4.1 forbids by name — the same nonce derivation
  this mission's acceptance criteria name. The record's "**Integration with ORR (RFC-0858) for
  route construction**" is therefore not an integration: the file it names is not on ORR's path.

> **Ratification — 2026-11-26.** The amendments RFC-0858's review loop made to **RFC-0853**
> — v1.2.0, v1.3.0, v1.4.0, v1.5.0, v1.6.0 and v1.6.1 — were **ratified by @mmacedoeu on
> 2026-11-26**, the same day RFC-0858 was Accepted. **RFC-0853's own §Version History is the
> authoritative home for what was ratified in it**; its ratification entry is v1.6.2. The
> corrections this amendment makes are the corrections the ratified text now carries: v1.2.0
> is the amendment that withdrew the forward-secrecy claim from §10, and the withdrawal above
> is the same withdrawal applied to this record.

## RFC

RFC-0853: Overlay Cryptography (OCrypt) — §10

## Summary

Implement the onion relay cryptographic extension with per-hop encryption, relay knowledge isolation, and deterministic randomness for nonce generation.

## Acceptance Criteria

- [x] Per-hop encryption: each relay layer uses distinct session key
- [x] Relay knowledge isolation: each relay knows only previous/next hop
- [x] Layered key derivation: X25519 shared secret → HKDF-BLAKE3 → per-hop keys
- [x] Deterministic randomness: HKDF-BLAKE3 derivation for consensus-safe random generation
- [x] Nonce uniqueness: HKDF-BLAKE3(session_key, "ocrypt:nonce:v1", ...)[0..12]
- [x] Forward secrecy: compromise of one relay doesn't expose full route
- [x] Integration with ORR (RFC-0858) for route construction
- [x] Unit tests: 10+ tests covering layered encryption, relay isolation, nonce uniqueness
- [x] `cargo fmt -- --check` passes
- [x] `cargo test -p octo-network` passes

## Claimant

@agent (Jcode)

## Location

`crates/octo-network/src/ocrypt/onion.rs` — removed, because RFC-0858's remediation
deleted the dead parallel implementation this mission created.

## Complexity

High

## Prerequisites

- Mission 0853: OCrypt Overlay Cryptography

> **Note:** This mission implements onion encryption primitives (OnionHop construction, per-hop key derivation). Mission 0858 implements route construction, relay selection, cover traffic, and proof-of-relay. Mission 0858 should depend on BOTH 0853 AND 0853b.

## Implementation Notes

- Per-hop encryption: encrypt for exit → wrap for middle → wrap for entry
- Relay sees: encrypted_next_hop + encrypted_payload_fragment (one layer) — **corrected 2026-11-26**: the accepted RFC's hop record (§2.7.2) has **no `encrypted_payload_fragment` field**; it carries the inclusion path instead, and the shipped `orr/types.rs` still declares the removed field. That is a live code defect, carried by mission `0858b`
- Deterministic randomness uses HKDF-BLAKE3 derivation per RFC-0853 §11
- Nonce MUST be unique per message — HKDF derivation ensures this

## Reference

- RFC-0853 §10: Onion Relay Extension
- RFC-0853 §11: Deterministic Randomness
