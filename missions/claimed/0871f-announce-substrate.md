---
name: 0871f-announce-substrate
description: "Implements the announce wire-contract amendment to RFC-0870 and RFC-0871. The announce body moves from quota-router-core (a Layer C crate) into the Layer 1 stable substrate octo-protocol, so a specialized node can announce itself without depending on the quota router. One codec (borsh), an explicit version field, a served-payload-kind declaration that replaces the model-overlap gate, unix-millisecond timestamps throughout, a typed-discriminator extension slot for router business data, a per-namespace announce payload kind, a network key derived from a shared secret with HKDF-Expand instead of blake3(network_id), and a signed envelope with a content-derived nonce and a real TTL. Draining per query is a canonical Dqa; accepted payment capabilities are MacaroonIds; the settlement recipient is a typed DID."
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-14T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0870
    - RFC-0871
    - RFC-0010
status: Claimed
---

# Mission `0871f-announce-substrate`

## Status

Claimed (2026-11-14). Implementation complete in the working tree; the pull
request has not been opened. `git push` and `gh pr create` require explicit
user instruction per `docs/05-process/engineering-rules.md` §Git workflow, so
this mission stops at "ready for review".

## RFC

RFC-0870 (Networking): Distributed Quota Router Network
RFC-0871 (Networking): Specialized Node Protocol Envelope

## Dependencies

- RFC-0870 (Networking): Distributed Quota Router Network — REQUIRED
- RFC-0871 (Networking): Specialized Node Protocol Envelope — REQUIRED
- RFC-0010 (Process): Canonical DID Codec — REQUIRED (the canonical DID the
  wallet node exposes, distinct from the envelope's signature-form DID)

Implementation dependencies:

- None. This mission is the substrate the deferred mission
  `0872a-specialized-node-identity-forms-and-response-envelope` builds on.

## What was wrong, and what this mission changed

The announce was one struct with three wire forms, in the wrong crate, with
the wrong key derivation, and nobody called it.

| #   | Defect                                                                                                                                                                                                           | Change                                                                                                                                                                                                        |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | `RouterAnnouncePayload` lived in `quota-router-core`, so a specialized node announcing itself had to depend on the quota router — a Layer C crate depending on another Layer C crate to speak a Layer 1 protocol | The announce body moved to `crates/octo-protocol/src/node.rs`, the Layer 1 stable substrate RFC-0871 §Lifecycle sketches it into. All four specialized nodes dropped their `quota-router-core` dependency     |
| 2   | Three codecs for one struct: bincode in the router, `serde_json` in the four specialized nodes                                                                                                                   | One codec — borsh, per RFC-0871 §Algorithms. The announce carries no `serde` surface, so there is no second encoding to drift                                                                                 |
| 3   | The `serde(default)` back-compat claim did not hold for the bodies actually on the wire                                                                                                                          | An explicit `version` field, version-gated on receive. A payload that predates the field no longer decodes, which is the point                                                                                |
| 4   | A wallet announced under `WALLET_SIGN_ED25519` — a _service_ kind — so the announce was unroutable                                                                                                               | A dedicated announce payload kind per node namespace: `WALLET_ANNOUNCE`, `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`, and the existing `QUOTA_ROUTER_ANNOUNCE`                          |
| 5   | The announce travelled in an unsigned envelope with a zero nonce and a zero TTL, making replay defense and expiry checks vacuous on the one message the mesh trusts to describe its members                      | `build_announce_envelope`: signed with the node's identity, content-derived nonce, real TTL                                                                                                                   |
| 6   | The HMAC key was `blake3(network_id)` — derived from public data, so anyone who knew the network id could forge an announce and inject a phantom peer                                                            | `derive_network_key` = `HKDF-Expand(ikm = shared_secret, info = network_id, L = 32)`. The shared secret is a required config field; the router's builder fails closed with `MissingNetworkSecret` without one |
| 7   | A node's role was unstated, so the router gated announces on LLM model overlap and dropped every announce from a node that served no model — a wallet, for instance                                              | The announce declares `served_payload_kinds`, and the router caches against those kinds with a 24-hour TTL. The model-overlap gate is gone                                                                    |
| 8   | `broadcast_announce` was dead code in all four specialized nodes                                                                                                                                                 | `start()` broadcasts the announce. `start()` is now `async`                                                                                                                                                   |
| 9   | The network id was the all-zero sentinel in every specialized node, and the wallet's identity binding was non-canonical                                                                                          | A real, configured network id; the wallet exposes `canonical_did()` (RFC-0010 hash form) separately from the envelope's signature-form DID                                                                    |
| 10  | `drain_per_query` was a bare `u128`; accepted payment capabilities were an inline `[u8; 16]`; the settlement recipient was a loose `String`                                                                      | `octo_determin::Dqa`; `octo_cap_macaroon::MacaroonId`; a typed `WireDid`                                                                                                                                      |
| 11  | Timestamps meant three different things: unix seconds in the builder, a process-local logical counter in the router, unix milliseconds in the RFC                                                                | Unix milliseconds everywhere the announce is concerned, from the injected `Clock`                                                                                                                             |
| 12  | The hand-rolled constant-time comparison in the announce module                                                                                                                                                  | `subtle::ConstantTimeEq`                                                                                                                                                                                      |

## Acceptance Criteria

- [x] The announce body lives in `crates/octo-protocol/src/node.rs`, and
      `quota-router-core` re-exports it for compatibility.
- [x] The announce body is borsh-encoded and has no `serde` surface.
- [x] The announce carries `version`, `node_id`, `network_id`,
      `served_payload_kinds`, `timestamp_ms`, `hmac`, and a
      typed-discriminator `extensions` slot.
- [x] `NodeId` and `NetworkId` are declared once, in the Layer 1 substrate,
      and re-exported by `quota-router-core` as `RouterNodeId` / `NetworkId`.
- [x] Each node namespace has its own announce payload kind, and
      `is_node_announce_payload_kind` distinguishes announce kinds from
      service kinds.
- [x] The announce travels in a signed envelope with a content-derived nonce
      and a real TTL.
- [x] The network key is derived with HKDF-Expand from a shared secret bound
      to the network id; the router's builder fails closed without a secret.
- [x] The router caches announces by served payload kind, with a 24-hour
      expiry, and no longer gates on model overlap.
- [x] All four specialized nodes announce from `start()`.
- [x] The four specialized nodes no longer depend on `quota-router-core`.
- [x] `drain_per_query` is a canonical `Dqa`; accepted payment capabilities are
      `MacaroonId`; the settlement recipient is a typed DID.
- [x] Announce timestamps are unix milliseconds, from the injected `Clock`.
- [x] The HMAC comparison uses `subtle::ConstantTimeEq`.
- [x] RFC version pins are stripped from the prose in the touched files.
- [x] RFC-0870 and RFC-0871 carry the amendment in their version histories.
- [x] `cargo clippy --all-targets -- -D warnings` green on every touched crate.
- [x] `cargo test` green on every touched crate, and on both standalone
      workspaces (`quota-router`, `quota-router-e2e-tests`).
- [x] The repository's document guards are green: `lint-rfc-anchors`,
      `lint-rfc-type-refs`, `lint_section_cites`, `lint_no_vh_accepted`,
      `lint_frontmatter`, and the doc-guard mutation suite.

### Type Coverage

| RFC Type / Field                                                                                              | Implemented By                                                                           |
| ------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `RouterAnnouncePayload`                                                                                       | `crates/octo-protocol/src/node.rs` (Layer 1)                                             |
| `NodeAnnounceExtension`                                                                                       | `crates/octo-protocol/src/node.rs`                                                       |
| `NodeId`                                                                                                      | `crates/octo-protocol/src/node.rs`                                                       |
| `NetworkId`                                                                                                   | `crates/octo-protocol/src/node.rs`                                                       |
| `NodeAnnounceBuilder`                                                                                         | `crates/octo-protocol/src/node.rs`                                                       |
| `SignedPayload`                                                                                               | `crates/octo-protocol/src/node.rs`                                                       |
| `derive_network_key`                                                                                          | `crates/octo-protocol/src/node.rs`                                                       |
| `build_announce_envelope`                                                                                     | `crates/octo-protocol/src/node.rs`                                                       |
| `SpecializedNode`                                                                                             | `crates/octo-protocol/src/node.rs` (declared; implementations deferred to mission 0872a) |
| `RouterAnnounceExtension` (router business data)                                                              | `crates/quota-router-core/src/node/announce.rs`                                          |
| `PricingPolicy`                                                                                               | `crates/quota-router-core/src/node/announce.rs`                                          |
| `RouterAnnounceBuilder` (router flavour)                                                                      | `crates/quota-router-core/src/node/announce.rs`                                          |
| Announce payload kinds (`WALLET_ANNOUNCE`, `IDENTITY_ANNOUNCE`, `REPUTATION_ANNOUNCE`, `CAPABILITY_ANNOUNCE`) | `crates/octo-protocol/src/payload_kind.rs`                                               |

No RFC type is unaccounted for. `SpecializedNode` is declared but not
implemented — the implementations are deferred to mission `0872a` because the
trait's `handle_payload` return contract is what that RFC settles.

## Implementation Guide

The RFCs are the specification: RFC-0870 §Phase 2 Mesh Expansion (amended) for
the wire contract, RFC-0871 §Node Role and §Test Vectors TV5 (amended) for the
role declaration. The code is the guide:

- `crates/octo-protocol/src/node.rs` — the substrate: payload, builder, HMAC
  trait, network-key derivation, envelope construction.
- `crates/quota-router-core/src/node/announce.rs` — the router's business data
  (capacities, pricing policy) as a router-namespaced extension.
- `crates/quota-router-core/src/node/handler.rs` — announce reception:
  borsh decode, HMAC verify, version gate, served-kind caching.
- `crates/quota-router-core/src/node/mod.rs` — the peer cache's announce
  entries and the 24-hour expiry.

## Claimant

@mmacedoeu

## Pull Request

#

## Notes

- **Breaking API changes, deliberately.** The four specialized nodes' `start()`
  methods are now `async`; their configs gained `network_id` and
  `network_secret` and dropped `network_key`; `QuotaRouterNodeConfig` gained
  `network_secret`; `QuotaRouterNodeBuilder::network_secret` is required, and
  the router's CLI TOML now requires a `network_secret` field. Each of these
  is a place where the old shape encoded a defect: an all-zero network id, a
  zero default HMAC key, or an unsigned envelope.
- **The `from_did` duality is deliberate and documented.** The envelope's
  `from_did` and `signer_did` carry the raw public key, because
  `verify_authorization_signature` recovers the verifying key from exactly
  those bytes. The RFC-0010 canonical DID is a hash and would not verify. The
  wallet exposes the canonical DID separately as `canonical_did()`. The
  _specification_ of which form belongs in which field was delegated to
  RFC-0872 and mission `0872a`; RFC-0872 has since named the forms and was
  Accepted on 2026-11-14, and RFC-0871 version 1.4 amended its doc comments
  to match. The code side —
  the helpers, the doc comments in `crates/octo-protocol`, and the response
  construction — is still mission `0872a`'s work.
- **What this mission deliberately did not do.** It did not delete the
  `quota-router-e2e-tests` suite; it made it loadable and current, and
  recorded the divergence in mission `0870-a`, whose second acceptance
  criterion ("must not be edited") this work set aside, with the reason
  written down there.
