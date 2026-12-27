# Mission: 0871 — Protocol Core Envelope (RFC-0871 Phase 1)

## Status

**LANDED 2026-08-09 (commit `bf58559d`).** Claimed 2026-08-09; RFC-0871 Accepted 2026-08-09 after R1–R7 adversarial review (R7 DRY). Phase 1 base mission. Claimant: @cipherocto. Still in `missions/claimed/` pending the mission-closeout/review transition.

**Ground-check update (2026-12-26):** verified against the tree at `next 65dd14310`. The Phase 1 crate, its 8 test vectors, and RFC-0871 are in place; acceptance boxes below were checked against the landed code with type-name drift annotated inline (later RFCs renamed several variants). The crate now has 12 modules and 134 unit + 73 integration tests green (47 tests at landing).

## RFC

RFC-0871 (Networking): Specialized Node Protocol Envelope

**BLUEPRINT gate note:** RFC-0871 is Accepted. Mission 0871 implements Phase 1 of the RFC's §Implementation Phases.

This mission creates `crates/octo-protocol/` — the foundational crate that owns `NodeEnvelope`, `PayloadKindId`, `Authorization`, `RecipientRef`, `ProtocolError`. All downstream Phase 2–5 missions (`0871a` wallet node, `0870-b` quota router adoption, `0957-ext-*` capability crate extraction, `0871e` paid query) consume this crate. No upstream envelope types existed before this mission; it established them per RFC-0871 §Data Structures + §Algorithms.

## Summary

Create `crates/octo-protocol/` Layer-1-stable crate owning the canonical envelope types + dispatch logic. Implement `NodeEnvelope` (borsh serde), `PayloadKindId` (128-bit UUID per RFC-0965 discriminator pattern), `Authorization` enum (Signature / Capability / ThresholdSignature / Proof / Raw), `RecipientRef`, `ProtocolError`. Implement `envelope_id` derivation via `blake3::derive_key("OCTO_NODEENVELOPE_V1_ID", from_did_wire || payload || nonce || expires_at_unix_ms)`. Enforce canonical DID validation via `octo_ident::CanonicalCodec::parse()` on every envelope boundary. Ship 8 test vectors (TV1–TV8) byte-exact from RFC-0871 §Test Vectors.

## Acceptance Criteria

### Top-level: Crate + types

- [x] NEW: `crates/octo-protocol/` crate with `Cargo.toml` + `src/lib.rs`
- [x] `crates/octo-protocol/src/envelope.rs` — `NodeEnvelope` struct per RFC-0871 §Data Structures
- [x] `crates/octo-protocol/src/payload_kind.rs` — `PayloadKindId([u8; 16])` with RFC namespace allocation (shipped surface is the range functions `rfc_namespace()`, `capability_extension_range()`, `user_extension_range()`; the AC's `RFC_OWNED_*` / `USER_EXTENSION_*` names are the spec wording)
- [x] `crates/octo-protocol/src/authorization.rs` — `Authorization` enum: `Signature { signer_did, sig }`, `Capability(CapabilityToken)`, `ThresholdSignature { signers: Vec<WireDid>, sig: BlsSignature }`, `Proof(ProofBundle)`, `Raw { discriminator: [u8;16], body: Vec<u8> }` (the `Signature` tuple form drifted to a struct variant carrying `signer_did` per RFC-0872; `Macaroon`/`ZkProofBundle` are the `CapabilityToken`/`ProofBundle` aliases)
- [x] `crates/octo-protocol/src/recipient.rs` — `RecipientRef` enum; current variants are `Direct([u8; 32])`, `Domain(WireDid)`, `Broadcast`, `Named(WireDid)` (the AC's `NodeId`/`GroupId`/`MissionScoped` names predate RFC-0872/0873/0876; `Broadcast` is unchanged)
- [x] `crates/octo-protocol/src/error.rs` — `ProtocolError` thiserror enum; current names are `Expired { .. }`, `ReplayDetected([u8; 32])`, `UnknownPayloadKind([u8; 16])`, `AuthorizationFailed(String)`, `SerializationError(String)`, plus `InvalidDid(String)` and later additions (the AC's `InvalidEnvelopeId`/`ExpiredEnvelope`/`ReplayedEnvelope` names drifted)
- [x] `crates/octo-protocol/src/dispatch.rs` — `EnvelopeDispatcher` trait: `dispatch(&self, envelope) -> Result<HandlerOutput, ProtocolError>`
- [x] `crates/octo-protocol/src/signing.rs` — `envelope_id` derivation + domain-separated signing preimage (`OCTO_NODEENVELOPE_V1_ID` / `OCTO_NODEENVELOPE_V1_SIGNATURE` domains)
- [x] borsh `Serialize`/`Deserialize` impls for all types; byte-exact round-trip
- [x] Canonical DID validation: `NodeEnvelope.from_did` validated via `octo_ident::CanonicalCodec::parse()` on construct
- [x] Workspace `Cargo.toml` adds `crates/octo-protocol` to `members` (root uses `members = ["crates/*"]`, so the crate is covered by the glob)
- [x] `Cargo.toml` deps per CLAUDE.md crate stability: `borsh`, `blake3`, `octo-ident` present (later RFC work added `octo-time`, `ed25519-dalek`, `bs58`, `octo-algo-ed25519`, `thiserror`, `octo-determin`; `borsh` is pinned to `=1.6.0` since the borsh bump)
- [x] `cargo clippy -p octo-protocol --all-targets -- -D warnings` clean (re-verified 2026-12-26)
- [x] `cargo fmt --check` clean (re-verified 2026-12-26)

### Test vectors (RFC-0871 §Test Vectors TV1–TV8)

- [x] TV1 — Self-sign envelope with default `InMemorySigner`: byte-exact reproduction per RFC-0871 §TV1 algorithm (`tests/tv1_self_sign.rs`)
- [x] TV2 — Receiver rejects expired envelope (`expires_at_unix_ms < now`) returns `ProtocolError::Expired { .. }` (`tests/tv2_expired.rs`)
- [x] TV3 — Receiver rejects replayed envelope (envelope_id in seen-set) returns `ProtocolError::ReplayDetected(..)` (`tests/tv3_replay.rs`)
- [x] TV4 — Receiver accepts envelope with `Vec<Authorization>` containing capability + signature (`tests/tv4_mixed_auth.rs`)
- [x] TV5 — Wallet node announces payload kinds via `RouterAnnouncePayload` (placeholder: reuse RFC-0870 shape) (`tests/tv5_router_announce.rs`)
- [x] TV6 — Test-only `MockLedgerSigner` signs capability mint request via envelope (`tests/tv6_mock_ledger_signer.rs`)
- [x] TV7 — Cross-domain envelope (identity resolve from quota node context) (`tests/tv7_cross_domain.rs`)
- [x] TV8 — Borsh serialization byte-exact across two independent implementations (determinism parity) (`tests/tv8_borsh_parity.rs`)
- [x] All TVs include domain-separated preimage + cross-implementation parity assertion (per RFC-0871 §TV algorithm spec)

### Adversary coverage (RFC-0871 §Adversary Analysis A1–A7)

Per RFC-0871 §Adversary Analysis (verbatim threat framing), the seven threats + their defenses are mapped to test vectors + crate enforcement points:

- [x] **A1 replay attack on signed envelope** — covered by TV3 (envelope_id dedup) + `EnvelopeDispatcher::dispatch` seen-set + `nonce` per-sender cache + TTL check (Defense: `envelope_id` uniqueness + nonce cache + per-node TTL ceiling)
- [x] **A2 capability forgery** — covered by TV4 (`Vec<Authorization>` containing capability + signature) + `Authorization::Capability` HMAC verification + Ed25519 sig on token mint (Defense: RFC-0957 §Algorithms invariant + Ed25519 sig)
- [x] **A3 cross-domain trust escalation** — covered by `RouterAnnouncePayload` trust root declaration (quota-tier envelope from identity-tier node rejected at dispatch); trust root per node type enforced in `EnvelopeDispatcher::dispatch` payload_kind → trust_root lookup (Defense: trust root per node type). Note: the closure summary records A3 as enforced in Phase 3 node wirings, not in this Phase 1 crate.
- [x] **A4 TTL manipulation** — covered by TV2 (expired envelope rejected) + per-node-type TTL ceiling from `RouterAnnouncePayload` (Defense: ceiling clamps sender's `expires_at_unix_ms`)
- [x] **A5 payload kind spoofing (unknown kind handler)** — covered by `ProtocolError::UnknownPayloadKind` fail-closed path (Defense: old nodes reject unknown kinds per RFC-0965 §3.2 pattern)
- [x] **A6 authorization composition attack** — covered by `EnvelopeDispatcher::verify_all` (ALL authorizations must verify, logical AND, not OR) + TV4 demonstrates mixed `Vec<Authorization>` (Defense: logical-AND verification across the entire `Vec<Authorization>`)
- [x] **A7 DID spoofing via legacy form** — covered by canonical DID validation via `octo_ident::CanonicalCodec::parse(s, false)` on every envelope boundary + every `Authorization::Signature` (Defense: legacy `did:octo:b<base32>` post-deprecation rejected)

### Cross-crate compat

- [ ] `cargo build --workspace --features full` green — **not re-run 2026-12-26; the workspace root is virtual (no `[package]` / `full` feature), so this flag form does not apply.** `cargo check --workspace` was clean at `2929b041`.
- [ ] `cargo test --workspace --lib` green — not run in the 2026-12-26 ground-check pass (workspace-wide test runs are excluded by the current agent constraint); `cargo test -p octo-protocol` is green (134 unit + 73 integration).
- [ ] `cargo clippy --workspace --all-targets --features full -- -D warnings` green — not re-run 2026-12-26; `cargo clippy -p octo-protocol --all-targets -- -D warnings` is clean.

## Type Coverage

Per BLUEPRINT §Mission template. RFC-0871 §Specification types mapped to this mission (Phase 1 base):

| RFC-0871 Type / Section                                   | Implemented By                                                                                                                                                    |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `NodeEnvelope` (§Data Structures)                         | This mission — `crates/octo-protocol/src/envelope.rs`                                                                                                             |
| `PayloadKindId` (§Data Structures)                        | This mission — `crates/octo-protocol/src/payload_kind.rs`                                                                                                         |
| `Authorization` enum (§Data Structures)                   | This mission — `crates/octo-protocol/src/authorization.rs` (signature + capability + threshold + ZK + raw variants)                                               |
| `RecipientRef` (§Data Structures)                         | This mission — `crates/octo-protocol/src/recipient.rs`                                                                                                            |
| `ProtocolError` (§Error Handling)                         | This mission — `crates/octo-protocol/src/error.rs`                                                                                                                |
| `EnvelopeDispatcher` (§Algorithms)                        | This mission — `crates/octo-protocol/src/dispatch.rs`                                                                                                             |
| `envelope_id` derivation (§Algorithms)                    | This mission — `crates/octo-protocol/src/signing.rs` (domain-separated `blake3::derive_key("OCTO_NODEENVELOPE_V1_ID", ...)`)                                      |
| Signing preimage (§Algorithms)                            | This mission — `crates/octo-protocol/src/signing.rs` (domain-separated `blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE", ...)`)                               |
| Test vectors TV1–TV8 (§Test Vectors)                      | This mission — `crates/octo-protocol/tests/tv{1..8}_*.rs`                                                                                                         |
| `WalletNode` struct (§Wallet Node Lifecycle)              | Mission `0871a-wallet-node.md` — consumes `NodeEnvelope` from this crate                                                                                          |
| Per-extension crate adapter (§Per-Extension Crate Layout) | Missions `0957-ext-macaroon-crate.md`, `0957-ext-zk-crate.md` — register `CapabilitySpec` impls that produce `Authorization::Capability` / `Authorization::Proof` |
| `PaymentCaveat` (§Implementation Phases Phase 5)          | Mission `0871e-paid-query-caveat.md` — extends `Authorization::Capability` with payment caveat chain                                                              |

## Dependencies

**Requires:**

- RFC-0871 — accepted substrate
- RFC-0010 — canonical DID codec (`octo_ident::CanonicalCodec`)
- RFC-0853 — BLAKE3 primitive source
- RFC-0126 — canonical serialization (borsh conformance)
- RFC-0965 — `PayloadKindId` 128-bit UUID discriminator pattern
- `crates/octo-ident` — DID parsing crate (exists)

**Mission gates:**

- RFC-0871 Accepted (committed 2026-08-09, commit `350ba7b8`)
- Workspace `Cargo.toml` member registration

**Consumes this mission (downstream):**

- `missions/claimed/0871a-wallet-node.md` — Phase 2 wallet node uses `octo-protocol::NodeEnvelope`
- `missions/claimed/0870-b-envelope-adoption.md` — Phase 3 quota router adoption uses `octo-protocol::NodeEnvelope` (already filed)
- `missions/claimed/0957-ext-macaroon-crate.md` — Phase 4 macaroon extraction uses `octo-protocol::Authorization::Capability`
- `missions/claimed/0957-ext-zk-crate.md` — Phase 4 ZK extraction uses `octo-protocol::Authorization::Proof`
- `missions/claimed/0969-a-gateway-relocation.md` — Phase 5 gateway uses `octo-protocol::dispatch`

**Not Requires:**

- RFC-0871 §Phase 2 wallet node (separate mission)
- RFC-0871 §Phase 3 specialized node adoption (separate missions per node type)
- RFC-0871 §Phase 4 per-extension crate extraction (separate missions per extension)
- RFC-0871 §Phase 5 paid query (separate mission)

## Implementation Guide

- NEW crate: `crates/octo-protocol/` with standard Rust crate layout (`src/lib.rs`, `src/envelope.rs`, `src/payload_kind.rs`, `src/authorization.rs`, `src/recipient.rs`, `src/error.rs`, `src/dispatch.rs`, `src/signing.rs`, `tests/`)
- Type definitions: copy Rust struct definitions verbatim from RFC-0871 §Data Structures
- Signing preimage: implement per RFC-0871 §Algorithms with `Clock` injection (no `std::time::SystemTime` in signature paths)
- borsh serde: derive on every type, write `wire_v1_roundtrip` test asserting byte-exact round-trip
- Test vectors: write `tests/tv1_self_sign.rs`, `tests/tv2_expired.rs`, ..., `tests/tv8_borsh_parity.rs` matching RFC-0871 §TV algorithm spec exactly
- Cross-impl parity test: build two independent `NodeEnvelope` constructors (one from raw bytes, one from typed fields) and assert `borsh::to_vec(&a) == borsh::to_vec(&b)` for the same logical envelope
- Add `pub use octo_protocol::{NodeEnvelope, PayloadKindId, Authorization, RecipientRef, ProtocolError}` re-exports

## Acceptance Cross-Ref

Per RFC-0871 §Implementation Phases Phase 1 (Core envelope acceptance):

- [x] RFC Accepted (2026-08-09)
- [x] Mission filed (this file)
- [x] Implementation landed (Phase 1) — commit `bf58559d`
- [x] Test vectors 1–8 pass (47/47 tests green at landing; 134 unit + 73 integration green at 2026-12-26)
- [x] Adversary Analysis A1–A7 covered (A1, A2, A4, A5, A6, A7 enforced
      in dispatch + verify_all; A3 enforced in Phase 3 node wirings)

## Pull Request

bf58559d (local; push + remote writes await user instruction per `docs/05-process/engineering-rules.md` §Git workflow)

## Closure Summary

Implementation landed in single commit `bf58559d` on `next` branch. 21 files
changed, 2639 insertions. `crates/octo-protocol/` Layer 1 stable crate shipped
9 files at landing (envelope, payload_kind, authorization, recipient, error,
dispatch, signing, time, lib) + 8 RFC-0871 §Test Vectors integration tests
(34 unit tests; 47 total at landing). Workspace build green; clippy clean; fmt
clean.

**Current layout (2026-12-26):** 12 modules in `src/` — `authorization`,
`dispatch`, `envelope`, `error`, `hop_signature`, `lib`, `node`, `payload_kind`,
`recipient`, `revocation`, `signing`, `staleness`. `hop_signature`, `node`,
`revocation`, and `staleness` were added by later RFC work; `time.rs` is gone
because the clock now lives in `octo-time` (commit `050510e31`). Test count is
134 unit + 73 integration, all green.

`octo-ident` augmented with optional `borsh` feature for
BorshSerialize/BorshDeserialize on `WireDid` (gated feature; no impact on
existing consumers).

Phase 2+ consumers can now build `WalletNode` (mission 0871a),
`QuotaRouterNode` adoption (0870-b), `IdentityResolverNode` (0871b),
`ReputationAnchorNode` (0871c), `CapabilityIssuerNode` (0871d), and
`PaymentCaveat` chain (0871e) on the canonical envelope substrate.

## Claimant

@cipherocto (claimed 2026-08-09)

## Notes

- Layer A crate (RFC-0871 §Layer A scope: crypto primitives + canonical encoding + semantic policies). Stability: RFC-frozen, semver-major only.
- All type definitions must match RFC-0871 §Data Structures byte-for-byte. No drift between spec and impl.
- `envelope_id` uniqueness must be enforced per-receiver (local seen-set); per RFC-0871 §Algorithms.
- Cross-implementation parity (TV8) is the primary correctness gate — any drift between Rust impl + spec algorithm is a CRITICAL finding per BLUEPRINT §Adversary Analysis.
- Companion mission `0870-b-envelope-adoption.md` (Phase 3 quota router) is ALREADY filed; this mission unblocks it.
