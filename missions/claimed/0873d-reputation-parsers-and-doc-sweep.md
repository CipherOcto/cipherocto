---
name: 0873d-reputation-parsers-and-doc-sweep
description: "Implements RFC-0873 Phase 4 (DID String Forms — One Identity Form and a Migration). Two CLI commands parse the same 52 reputation bytes under two different DID spellings — 'octo network reputation show' wants did:octo:0x<104-hex> and 'octo reputation show' wants did:octo:<104-hex> — while the reputation substrate emits the canonical form, so neither command accepts what the substrate produces. This mission replaces both parsers with one that accepts the form the substrate emits, and sweeps the doc comments, error strings and CLI help that still call a non-canonical form canonical. Open since RFC-0873 was Accepted on 2026-11-15."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-15T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0873
    - RFC-0010
    - mission-0873a
---

# Mission `0873d-reputation-parsers-and-doc-sweep` — CLAIMED 2026-11-27

> **CLAIMED — @mmacedoeu, 2026-11-27.**
>
> RFC-0873 was Accepted on 2026-11-15 after a 4-round adversarial review (76 findings, all
> closed), so the deferral trigger is resolved and this mission is claimed for implementation.
>
> The parser replacement follows the elected form; the doc sweep follows the vocabulary.

## Status

Claimed (2026-11-27). Claimant: @mmacedoeu. RFC-0873 is Accepted; the mission is claimed for
implementation. **Phase 4 is implemented and committed** — the two CLI parsers read the form
the substrate emits, the retired spellings are refused, and the doc sweep is done.

**The implementation changed an Accepted RFC's published vectors, and that RFC is amended.**
RFC-0011-r §Test Vectors `tv_net10_4` through `tv_net10_11` pinned the CLI's `peer_did`
input to the retired `did:octo:0x<104-hex>` spelling — a spelling RFC-0873 retired when it
elected the canonical DID as the one identity form. **RFC-0011-r is amended in v1.1.0**
(2026-11-27): the input spelling is the canonical wire form `did:octo:z<base58btc>`, the
vectors that pinned the hex spelling are amended, and the two `pastejacking-defense-*` error
names are replaced by one `not-canonical-wire-form`. **The substrate's wire format is
untouched** — the subcommands, the envelopes, the exit codes and the trait are unchanged; what
changed is what the operator types, because a command that could not read the substrate's own
output was not usable.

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

- [x] `octo network reputation show` accepts the form the reputation
      substrate emits.
- [x] `octo reputation show` accepts the same form.
- [x] Neither command accepts the two retired hex spellings of the
      reputation identifier, and each rejection names the shape it rejected.
- [x] The wallet's `identity_record` module doc, the `Did` newtype doc, the
      `IdentityRecord.did` doc and the role binding's error text no longer
      describe a non-canonical form as canonical.
- [x] A repository-wide sweep finds no code comment, error string or CLI help
      text that describes a non-canonical DID form as canonical. The sweep's
      result is recorded in the mission's Notes.
- [x] The error strings in `octo-ident` are swept too:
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

## Implementation — landed 2026-11-27

| What                                                                     | Where                                                                                                                                                        |
| ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| the inverse decoder for the canonical wire form                          | `crates/octo-reputation/src/types.rs` — `RecorderDid::from_wire`, and `RecorderDid::has_zero_discriminator`                                                  |
| the CLI's two parsers read that form                                     | `crates/octo-cli/src/commands/reputation.rs` (`parse_did_bytes`) and `crates/octo-cli/src/commands/network.rs` (`parse_reputation_peer_did`)                 |
| the retired hex spellings are refused, each naming the shape it rejected | both parsers; the network one answers `ConfirmationRequired`, the reputation one `IdentityNotFound`                                                          |
| the doc sweep                                                            | `crates/octo-wallet/src/identity_record.rs`, `crates/octo-wallet/src/identity.rs`, `crates/octo-cli/src/commands/network.rs`, `crates/octo-ident/src/lib.rs` |
| **the RFC that pinned the retired spelling is amended**                  | `rfcs/accepted/process/0011-r-oct-cli-network-phase-10.md` — v1.1.0                                                                                          |

**The decoder, and the invariant it rests on.** The substrate's encoder
(`RecorderDid::to_wire`) emits the RFC-0010 canonical wire form
`did:octo:z<base58btc>`, and the RFC-0010 codec's `raw_to_wire` **truncates to
the 32-byte hash prefix** — so the 20-byte version discriminator does not
travel on the wire. Every construction in the tree fills that tail with zeros
(`sync_peer_to_recorder_did`, `peer_id_to_recorder_did`), and `from_wire`
restores exactly that, so a DID that went out through the substrate's encoder
comes back as the same 52 bytes. `has_zero_discriminator` is how a caller
checks the invariant, and a test pins the consequence: a DID whose tail is not
zero **does not survive the wire**.

**This mission does not touch the wire form itself.** The RFC-0010 (`z`,
base58btc) and RFC-0968 §2 (`b`, base32) spellings of the reputation
identifier disagree, and the disagreement is RFC-0873's FW-2. The decoder reads
the form the substrate emits **today**; the RFC-0968-A2 amendment, when it
lands, decides whether there is a second spelling to read.

**Verification:** `cargo test -p octo-cli --lib` passes (**595** tests),
`cargo test -p octo-ident -p octo-wallet` passes (**120** + **354**),
`cargo clippy -p octo-ident -p octo-wallet -p octo-reputation -p octo-cli
--all-targets` is clean, and the RFC linters report no new finding (the anchor
baseline moved by three lines, because the amended vectors shifted them).

## Notes

**This mission does not touch the reputation identifier's wire form.** The
RFC-0010 and RFC-0968 disagreement about it is RFC-0873's FW-2, and this
mission only removes the two parsers that each invented their own spelling.

**The sweep is a repository-wide grep, not a guess.** The mission's Notes
record the exact command and its output, so a later change that reintroduces
a "canonical" claim for a non-canonical form is visible.

**The sweep, run 2026-11-27 (after this mission's change).**

```
$ grep -rnEi "canonical[^.]{0,60}(did:octo:(0x)?<[a-z0-9]{0,12}(hex|encoded)|bare hex|legacy hex)" --include=*.rs crates/ \
    | grep -viE "retired|legacy hex form|must not|not the canonical|no longer|before the|until the|not be"
0 lines
```

**What the sweep found, and what it did not.** The sweep looks for a claim
that a **non-canonical** form **is** canonical. It returns **zero** lines:
after this change no code comment, error string or CLI help text in `crates/`
describes a hex spelling as canonical. The exclusions in the second grep are
the sentences that legitimately mention a retired form **as retired** — the
identity_record module's correction, the RFC-0011-r amendment's own rows, and
the CLI's new "the retired spelling is not accepted" text.

**The sites the sweep changed.** `crates/octo-wallet/src/identity_record.rs`
(the module doc, the `Did` newtype doc, the `IdentityRecord.did` doc and the
`IdentityRotationEvent.successor_did` doc), `crates/octo-cli/src/commands/network.rs`
(five doc and help sites), `crates/octo-ident/src/lib.rs` (the
`DidError::LegacyFormExpired` text), `crates/octo-wallet/src/identity.rs` (the
`IdentityKey::did()` doc, which now names the migration that follows it), and
`crates/octo-cli/src/commands/reputation.rs` and
`crates/octo-cli/src/commands/network.rs` (the two parsers).

**A claim the mission made that the tree had already overtaken.** The mission
named the role binding's error text as one that "describes a non-canonical form
as canonical". **That string no longer exists**: the role binding's DID
handling moved to `crates/octo-role/src/select.rs` when RFC-0873's producers
were switched, and its text is now "operator DID {did} is not a recognized
identity form: {e}" — which names the shape it rejected and is correct.
