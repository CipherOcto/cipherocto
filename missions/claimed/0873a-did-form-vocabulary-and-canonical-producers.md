---
name: 0873a-did-form-vocabulary-and-canonical-producers
description: "Implements RFC-0873 Phase 1 (DID String Forms — One Identity Form and a Migration). CLAIMED and landed 2026-11-15: the vocabulary module, the canonical producers, the key-from-key paths and the identity registry's write check are in the tree. The gap: One Ed25519 key is currently nameable by four DID strings in this tree: did:octo:<hex> (IdentityKey::did), did:octo:0x<hex> (the CapabilitySigner::did default), did:octo:z<base58(pk)> (the wallet node's mint issuer_did) and did:octo:z<base58(blake3(pk))> (the RFC-0010 canonical form). This mission builds the one vocabulary module that names every form (octo_ident::did_forms), reduces RFC-0872's two helpers to delegations, switches the CapabilitySigner::did default to the canonical form, moves the role-binding and domain-coordinator paths off 'recover a key out of a DID' onto 'take the key from the signer', and corrects the wallet node's bundle issuer_did. Unblocked on 2026-11-15: RFC-0873 was Accepted after a 4-round adversarial review, so the choice of the identity form is settled."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.2"
  depends_on:
    - RFC-0873
    - RFC-0010
    - RFC-0872
---

# Mission `0873a-did-form-vocabulary-and-canonical-producers` — CLAIMED 2026-11-15

> **CLAIMED — @mmacedoeu, 2026-11-15.**
>
> The work below was deferred while RFC-0873 was Draft, because the decision
> it encodes — **which** DID string form is the identity form — belongs to
> the RFC review and not to a mission. RFC-0873 was Accepted on 2026-11-15
> after a 4-round adversarial review (76 findings, all closed), which settled
> it: the RFC-0010 canonical DID is the identity form, the signature form is
> envelope-only, and the two legacy hex forms are retired. Per
> `docs/BLUEPRINT.md` §Mission Lifecycle, a Deferred mission returns to Open
> when its upstream blocker is resolved, and an Open mission moves to Claimed
> on claim.

## Status

Claimed (2026-11-15). Claimant: @mmacedoeu. RFC-0873 is Accepted; the
deferral trigger is resolved, the mission is claimed, and Phase 1 is
implemented.

## RFC

RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration

## Dependencies

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — REQUIRED (this mission implements its Phase 1)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — REQUIRED (the canonical DID form and its derivation)
- RFC-0872 (Networking): Specialized Node Identity Forms and Response Envelope — REQUIRED (the envelope identity representations this mission's vocabulary module re-exports)

## The gap, measured

One key, four spellings:

| Producer                                               | String                                                 |
| ------------------------------------------------------ | ------------------------------------------------------ |
| `octo_wallet::IdentityKey::did()`                      | `did:octo:<64-hex>`                                    |
| `octo_cap_macaroon::CapabilitySigner::did()` (default) | `did:octo:0x<64-hex>`                                  |
| `octo_wallet_node`'s mint handler (`issuer_did`)       | `did:octo:z<base58(pk)>`                               |
| `octo_ident::CanonicalCodec::mint(pk)`                 | `did:octo:z<base58(blake3(BINDING_DOMAIN_HASH ‖ pk))>` |

Only the fourth is what the tree's own validators accept — the mesh peer
table, the capability issuer node and `AudienceId` all parse the canonical
form and reject the other three.

The two hex producers also _break the key out of the DID_ at two production
sites: `octo_role::build_handover_request` and
`octo_network::dc::admin_attest::bind_domain_coordinator` both call
`pubkey_from_did`, which only parses `did:octo:0x<64-hex>`. Under RFC-0873
Rule F5 a key is recovered from the key, never from a DID.

## Scope

RFC-0873 §Implementation Phases, Phase 1 — the vocabulary and the safe
producers. This mission writes no data migration and rewrites no stored
state.

## Acceptance Criteria

- [x] `octo_ident::did_forms` exists and exports exactly the API in RFC-0873
      §The vocabulary API: `canonical_did_from_key`, `signature_did_from_key`,
      `legacy_hex_did_to_key`, `legacy_marked_hex_did_from_key`,
      `legacy_unmarked_hex_did_from_key`, `parse_identity_did`,
      `identity_dids_equal`.
- [x] `canonical_did_from_key` is the RFC-0010 derivation — `CanonicalCodec::mint`
      followed by `raw_to_wire` — and is a pure function of the key.
- [x] `parse_identity_did` accepts the canonical form and both legacy hex
      forms, canonicalizes a legacy hex form by decoding the key it embeds and
      re-minting it, and rejects everything else with `DidError::UnrecognizedShape`.
- [x] `identity_dids_equal` compares two DIDs only through `parse_identity_did`,
      never by string equality on the raw values.
- [x] The two legacy hex producers are **removed** from the crate's public
      surface. They are not deprecated-and-kept: leaving two callable
      producers of a retired form in the tree is the parallel-abstraction
      trap the repository's design principles name, and RFC-0873 specifies
      their removal in Phase 1.
- [x] `octo_protocol::node::canonical_did_from_key` and
      `signature_did_from_key` keep their names, signatures and crate-root
      re-exports, and their bodies are one-line delegations to
      `octo_ident::did_forms`. The five crates that call them today still
      compile unchanged.
- [x] `CapabilitySigner::did`'s default returns the canonical DID of the
      signer's key. The `Box<dyn>` and `Arc<dyn>` blanket impls forward it
      unchanged.
- [x] `octo_role::select` compares the signer's DID with the operator DID
      through `identity_dids_equal` (RFC-0873 Rule F4), and a mismatch's
      diagnostic names the two DID values rather than saying only "does not
      match".
- [x] `octo_role::build_handover_request` derives the successor peer id from
      `signer.public_key_bytes()` and never from a DID string (Rule F5).
- [x] `bind_domain_coordinator` takes the operator's public key as an explicit
      parameter instead of recovering it from the operator DID, and the caller
      (`octo_role::select_domain_coordinator`) supplies the signer's key.
- [x] The wallet node's mint handler emits the canonical form for the
      bundle's `issuer_did`.
- [x] The CLI derives the operator DID from the signer's key rather than
      assembling it by string formatting (Rule F6). The dev-mode stub
      (`active_signer_for_did`) derives it the same way.
- [x] `CapabilitySigner::did`'s default returns the canonical DID for a
      32-byte key and the retired hex form for any other width, which the
      caller treats as unverified (RFC-0873 A1.1). The wallet's key is
      width-agnostic, and RFC-0873 defines no identity form for a non-32-byte
      key.
- [x] The governance vote path's Rule F4 comparison and Rule F11's
      write-time canonicalization land **together**, in one change. Landing
      F4 alone relaxes the voter binding while the duplicate-vote index is
      still keyed by the raw string, which makes the bypass reachable.
- [x] The identity registry's Rule F7/A5 write check rejects a row whose
      stored canonical hash is not the mint of its stored public key.
- [x] The wallet node's mint handler derives the bundle's `issuer_did` from
      the vocabulary module rather than by formatting key bytes into a DID
      string (Rule F6).
- [x] The domain-coordinator binding takes the operator's key from the
      signer, and where the operator DID names a different key, the binding's
      `domain_coordinator_id` and `binding_hash` change — recorded as a
      Rule F10 mapping by the binding's owner.
- [x] RFC-0873 TV-0873-1, TV-0873-2, TV-0873-3, TV-0873-5 and TV-0873-7 are
      implemented as tests, with byte-exact expectations where the RFC gives
      them.

### Type Coverage

| RFC type                                                  | Implemented by |
| --------------------------------------------------------- | -------------- |
| `did_forms` vocabulary module                             | This mission   |
| `canonical_did_from_key`                                  | This mission   |
| `signature_did_from_key`                                  | This mission   |
| `legacy_hex_did_to_key`                                   | This mission   |
| `legacy_marked_hex_did_from_key`                          | This mission   |
| `legacy_unmarked_hex_did_from_key`                        | This mission   |
| `parse_identity_did`                                      | This mission   |
| `identity_dids_equal`                                     | This mission   |
| `canonical_did_from_key` (the wallet's identity accessor) | Mission 0873b  |
| the wallet index migration (A6)                           | Mission 0873b  |
| the vote ledger's canonical index                         | Mission 0873c  |
| the binding store's re-keying                             | Mission 0873c  |
| the nonce counter's high-water mark                       | Mission 0873c  |
| the spend ledger's boundary rejection                     | Mission 0873c  |
| the vault's boundary rejection and rehash                 | Mission 0873c  |
| the reputation CLI parsers                                | Mission 0873d  |
| the doc sweep                                             | Mission 0873d  |

### Implementation Guide

- RFC-0873 §The vocabulary API — the exact signatures and semantics.
- RFC-0873 §Algorithms A1–A6 — the derivations.
- RFC-0873 Rules F1–F8, F6.1 — the rules this mission's code implements.

## Claimant

@mmacedoeu (claimed 2026-11-15, the same session that promoted RFC-0873 to
Accepted)

## Pull Request

pending — the implementation is committed on the `next` branch. No remote
write has been made: the branch is ahead of `origin/next` and no pull request
has been opened.

## Notes

**Why the vocabulary lives in `octo-ident`.** `octo-protocol` already depends
on `octo-ident`, so putting the module there adds no dependency edge.
`octo-ident` MUST NOT gain a dependency on `octo-protocol` — that would
close a Cargo cycle, and the crate manifest says so in terms.

**Why the legacy hex producers are removed rather than deprecated.** RFC-0873
specifies removal in Phase 1: their two consumers take the key from the
signer under Rule F5, and leaving them public would leave two callable
producers of a retired form in the tree — the parallel-abstraction trap the
repository's design principles name.

## Implementation record — 2026-11-15

**What landed.**

| Change                                                                         | File                                                                                                                                                                     |
| ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| the vocabulary module (A1, A1.1, A2, A3, A4) and its test vectors              | `crates/octo-ident/src/did_forms.rs` (new)                                                                                                                               |
| the module's export                                                            | `crates/octo-ident/src/lib.rs`                                                                                                                                           |
| the two helpers reduced to delegations                                         | `crates/octo-protocol/src/node.rs`                                                                                                                                       |
| `CapabilitySigner::did`'s default → the canonical form, with the A1.1 fallback | `crates/octo-cap-macaroon/src/signer.rs`                                                                                                                                 |
| the two legacy hex producers removed from the crate's public surface           | `crates/octo-cap-macaroon/src/signer.rs`                                                                                                                                 |
| the rule F4 comparison and the rule F11 canonical store key                    | `crates/octo-role/src/select.rs`                                                                                                                                         |
| the key-from-the-key path (`operator_pubkey_from_signer`)                      | `crates/octo-role/src/select.rs`                                                                                                                                         |
| `bind_domain_coordinator` takes the operator's public key                      | `crates/octo-network/src/dc/admin_attest.rs`                                                                                                                             |
| the identity registry's rule F7 / A5 write check                               | `crates/octo-ident-storage/src/did_registry.rs`, `crates/octo-ident/src/in_memory_did_registry.rs`, `crates/octo-ident/src/registry.rs` (the new `HashMismatch` variant) |
| rules F4 and F11 together on the vote path                                     | `crates/octo-governance/src/vote.rs`                                                                                                                                     |
| the CLI's operator DID derived from the key                                    | `crates/octo-cli/src/commands/identity.rs`                                                                                                                               |
| the bundle's `issuer_did` derived through the vocabulary module                | `crates/octo-wallet-node/src/handlers/mint.rs`                                                                                                                           |

**Two findings the implementation surfaced, and the RFC now records.**

1. **A canonical DID is not always accepted by the codec's `parse`.** The
   codec requires a 43–44 character payload, but a 32-byte base58btc payload
   is 42–44 characters — about one key in 256 has a 42-character payload and
   is rejected with `InvalidLength`. The vocabulary module therefore uses
   `wire_to_raw` rather than `parse`, and the canonical form is parseable
   through it for every key. The codec's own narrowness is recorded as
   RFC-0873 FW-5.
2. **The legacy base32 spelling is not accepted by the codec at all** — the
   codec's legacy path decodes 52 base32 characters into 32 bytes and then
   demands 52, so it always fails. The base32 spelling is therefore not a
   live second spelling of one identity; the live one is the signature form,
   which the codec accepts because `wire_to_raw` verifies only the payload's
   length. RFC-0873's version 1.3 records the correction, and
   `did_forms`'s tests pin both facts.

**Verification.** `cargo clippy --all-targets -- -D warnings` clean on the
workspace; `cargo test --workspace --lib` green; the per-crate lib suites
green (`octo-ident` 104, `octo-role` 36, `octo-cap-macaroon`, `octo-governance`,
`octo-network`, `octo-cli`, `octo-wallet-node`). The repository's lint
battery (`scripts/run-local-checks.sh --fast-only`) and the RFC linters
(`lint-rfc-anchors.py`, `lint-rfc-type-refs.py`, `lint_section_cites.sh`,
`lint_frontmatter.py`) are clean.

**Not landed here.** Phases 2–4 are missions `0873b`–`0873d`, which are
Open.
