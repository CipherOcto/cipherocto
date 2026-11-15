---
name: 0873d-reputation-parsers-and-doc-sweep
description: "Implements RFC-0873 Phase 4 (DID String Forms — One Identity Form and a Migration). Two CLI commands parse the same 52 reputation bytes under two different DID spellings — 'octo network reputation show' wants did:octo:0x<104-hex> and 'octo reputation show' wants did:octo:<104-hex> — while the reputation substrate emits the canonical form, so neither command accepts what the substrate produces. This mission replaces both parsers with one that accepts the form the substrate emits, and sweeps the doc comments, error strings and CLI help that still call a non-canonical form canonical. Open since RFC-0873 was Accepted on 2026-11-15."
status: OPEN
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0873
    - RFC-0010
    - mission-0873a
---

# Mission `0873d-reputation-parsers-and-doc-sweep` — OPEN

> **OPEN.** RFC-0873 was Accepted on 2026-11-15 after a 4-round adversarial
> review, so the deferral trigger is resolved and this mission is available
> to claim.
>
> The parser replacement follows the elected form; the doc sweep follows the
> vocabulary. Both are deferred with the RFC.

## Status

Open (2026-11-15). RFC-0873 is Accepted; the deferral trigger is resolved.
Unclaimed.

## RFC

RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration

## Dependencies

- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — REQUIRED (this mission implements its Phase 4)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — REQUIRED (the canonical DID form and its derivation)

Implementation dependencies (must land before this mission):

- Mission 0873a — the vocabulary module whose names the sweep applies.

## The gap, measured

The reputation identifier is a 52-byte structure. The substrate renders it
through the canonical codec, so the wire form it produces is the canonical
one. But the two CLI commands that accept it each invented their own
spelling:

| Command                        | Accepted spelling                |
| ------------------------------ | -------------------------------- |
| `octo network reputation show` | `did:octo:0x<104-hex>`           |
| `octo reputation show`         | `did:octo:<104-hex>` (no marker) |

Neither accepts what the substrate emits, and neither accepts the other's
spelling. The core's own compatibility parser accepts only the canonical and
the legacy base32 forms.

Separately, the doc sweep: the wallet's `identity_record` module doc asserts
that "the canonical DID form is `did:octo:<encoded-pubkey>`" — the opposite
of the truth — and the `Did` newtype, `IdentityRecord.did` and the role
binding's error text ("is not a canonical `did:octo:0x<hex>` form") repeat
the claim that a retired form is canonical.

## Scope

RFC-0873 §Implementation Phases, Phase 4 — the remaining parsers and the
doc sweep.

## Acceptance Criteria

- [ ] `octo network reputation show` accepts the form the reputation
      substrate emits.
- [ ] `octo reputation show` accepts the same form.
- [ ] Neither command accepts the two retired hex spellings of the
      reputation identifier, and each rejection names the shape it rejected.
- [ ] The wallet's `identity_record` module doc, the `Did` newtype doc, the
      `IdentityRecord.did` doc and the role binding's error text no longer
      describe a non-canonical form as canonical.
- [ ] A repository-wide sweep finds no code comment, error string or CLI help
      text that describes a non-canonical DID form as canonical. The sweep's
      result is recorded in the mission's Notes.
- [ ] The error strings in `octo-ident` are swept too:
      `DidError::LegacyFormExpired` names `DidCodec::mint` while the callable
      type is `CanonicalCodec`, and that message is the one RFC-0873 makes
      load-bearing for "the diagnostic names the retired form and points at
      the canonical form".

### Type Coverage

| RFC type                                  | Implemented by |
| ----------------------------------------- | -------------- |
| the reputation peer DID parser            | This mission   |
| the reputation DID parser                 | This mission   |
| the doc sweep                             | This mission   |
| the `did_forms` vocabulary module         | Mission 0873a  |
| the wallet index migration (A6)           | Mission 0873b  |
| the vote ledger's canonical index         | Mission 0873c  |
| the binding store's re-keying             | Mission 0873c  |
| the nonce counter's high-water mark       | Mission 0873c  |
| the spend ledger's boundary rejection     | Mission 0873c  |
| the vault's boundary rejection and rehash | Mission 0873c  |

## Claimant

Unclaimed.

## Pull Request

#

## Notes

**This mission does not touch the reputation identifier's wire form.** The
RFC-0010 and RFC-0968 disagreement about it is RFC-0873's FW-2, and this
mission only removes the two parsers that each invented their own spelling.

**The sweep is a repository-wide grep, not a guess.** The mission's Notes
record the exact command and its output, so a later change that reintroduces
a "canonical" claim for a non-canonical form is visible.
