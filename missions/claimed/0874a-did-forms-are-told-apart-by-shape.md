---
name: 0874a-did-forms-are-told-apart-by-shape
description: "Implements RFC-0874 (The DID Forms Are Told Apart by Shape). The gap: `parse_identity_did` in `crates/octo-ident/src/did_forms.rs` refuses any DID that starts with the string `did:octo:b` BEFORE it tests whether the string is a legacy hex DID — and a legacy hex DID's payload is 64 hex characters, whose first character is `b` in one case in sixteen. So roughly 1 in 16 unmarked legacy hex DIDs (`did:octo:b…`) is unreadable: the parser reports `UnrecognizedShape` for a well-formed identity. Both live call sites canonicalize first (`crates/octo-governance/src/vote.rs`, `crates/octo-role/src/select.rs`), so the failure is a loud refusal rather than a silent mis-comparison — a vote or a role selection fails outright for one key in sixteen. The RFC discriminates the DID forms by SHAPE rather than by prefix, refuses the retired base32 spelling by its own diagnostic (`DidError::LegacyFormExpired`), and makes the identity comparison fallible (`identity_dids_equal_checked`). Unblocked on 2026-11-19: RFC-0874 was Accepted after two adversarial review rounds (35 findings, all closed)."
status: CLAIMED
metadata:
  node_type: mission
  type: implementation
  created: 2026-11-19T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0874
    - RFC-0873
    - RFC-0010
---

# Mission `0874a-did-forms-are-told-apart-by-shape` — CLAIMED 2026-11-19

> **CLAIMED — @mmacedoeu, 2026-11-19.**
>
> RFC-0874 was Accepted on 2026-11-19 after two adversarial review rounds (35 findings: 1
> CRITICAL, 7 HIGH, 19 MEDIUM, 8 LOW — all closed). The RFC is the specification; this mission
> is its implementation.

## Status

Claimed (2026-11-19). Claimant: @mmacedoeu. RFC-0874 is Accepted; the mission is claimed for
implementation.

## RFC

RFC-0874 (Networking): The DID Forms Are Told Apart by Shape

## Dependencies

- RFC-0874 (Networking): The DID Forms Are Told Apart by Shape — REQUIRED (this mission
  implements it)
- RFC-0873 (Networking): DID String Forms — One Identity Form and a Migration — REQUIRED (the
  rules this RFC amends)
- RFC-0010 (Process): Canonical OctoID Identifier Codec — REQUIRED (the canonical form and its
  derivation)

## The gap, measured

`parse_identity_did` (`crates/octo-ident/src/did_forms.rs`) reads an identity DID:

```rust
if did.starts_with("did:octo:b") {
    return Err(DidError::UnrecognizedShape);
}
if did.starts_with("did:octo:z") { /* canonical or signature form */ }
// … the legacy hex forms
```

The base32 refusal is a **prefix** test where it has to be a **shape** test. The retired base32
spelling is `did:octo:b` + 52 base32 characters (62 characters total); the unmarked legacy hex
spelling is `did:octo:` + 64 hex characters, whose **first** character is `b` in one case in
sixteen. Both start with the string `did:octo:b`, and the base32 branch runs first — so one
legacy hex DID in sixteen is refused with `UnrecognizedShape`.

The two live call sites canonicalize before they compare
(`crates/octo-governance/src/vote.rs:377`, `crates/octo-role/src/select.rs:131`), so the
failure is loud: the vote path and the role-selection path reject the DID outright rather
than comparing the wrong identity.

## Scope

In scope:

1. `parse_identity_did` discriminates by shape, in the RFC's order: the legacy hex form (64
   hex characters, marked or unmarked) is read and canonicalized; the `did:octo:z` form is
   read as today; the retired base32 spelling is refused with `DidError::LegacyFormExpired`;
   anything else is `DidError::UnrecognizedShape`.
2. The base32 branch tests the **shape**: `did:octo:b` + exactly 52 characters of the RFC 4648
   §6 lowercase no-padding alphabet, whose **final** character is `a` or `b` (the last
   character encodes only four significant bits).
3. `identity_dids_equal_checked(&str, &str) -> Result<bool, DidError>` is added; the infallible
   `identity_dids_equal` becomes its documented wrapper.
4. The regression test: every first byte of the key (0x00…=0xff), for both legacy hex
   spellings, reads and canonicalizes to the same identity.

Out of scope:

- The per-artifact migration state (RFC-0873 §Migration) — this mission changes the
  vocabulary layer only. Rule F3's post-migration refusal belongs to the artifact owner.
- The base32 spelling's producers — none exist; the spelling is retired, not emitted.
- RFC-0875's check set and RFC-0876's recipient rule — separate missions.

## Acceptance criteria

- `cargo clippy --all-targets --all-features -- -D warnings` passes with zero warnings.
- `cargo test -p octo-ident` passes, including the new first-byte regression test.
- `cargo test` for the workspace passes (the change is in a Layer B crate; no other crate's
  behaviour may change except where the defect was the point).
- The test vectors TV-0874-1 … TV-0874-9 and TV-0874-11 from the RFC are implemented as
  tests, each with the RFC's own name.
- TV-0874-10 (the artifact owner's Rule F3 obligation) is not implemented here; the mission
  records it as belonging to the per-artifact migrations.

## Key files to modify## Implementation — landed 2026-11-19

| Commit     | What                                                                            |
| ---------- | ------------------------------------------------------------------------------- |
| `47cbf26a` | the shape-first discrimination, `identity_dids_equal_checked`, the vector tests |

**Verification:** `cargo test -p octo-ident` passes (114 unit tests plus the vector
integration tests), `cargo clippy -p octo-ident --all-targets --all-features -- -D warnings` is
clean, and the governance and role crates that consume the comparison still pass.

**One correction during implementation.** The RFC's base32 terminal-character rule was wrong
and was corrected in RFC-0874 revision 1.3: 52 base32 characters carry 260 bits against a
32-byte value's 256, so the final character holds ONE significant bit and four padding bits,
and its alphabet index is `0` (`a`) or `16` (`q`) — not `a` or `b`. The rule had refused
roughly half of the retired base32 spellings as malformed instead of naming them as retired.
The RFC and the code were corrected together, and TV-0874-2 now covers both terminal
characters with a `b`-terminated near-miss.

**Status:** implemented, committed on `next`. Awaiting a pull request and a merge review.

| File                                 | Change                                                                                   |
| ------------------------------------ | ---------------------------------------------------------------------------------------- |
| `crates/octo-ident/src/did_forms.rs` | the shape-first discrimination; `identity_dids_equal_checked`; the tests                 |
| `crates/octo-ident/src/lib.rs`       | only if a helper is missing (the base32 alphabet and the encoder) — no new error variant |

## Risks

- **Public error surface.** No new `DidError` variant is added: `LegacyFormExpired` already
  carries the meaning. A caller that matches `DidError` exhaustively is unaffected.
- **A widened accept set.** The legacy hex branch now accepts one payload shape in sixteen
  that it used to refuse. That is the point, and TV-0874-4 (the negative control) guards
  against the widening going further than the shape.
- **Base32 near-misses.** A `did:octo:b` string of 62 characters whose final character is not
  `a` or `b` is `UnrecognizedShape`, not `LegacyFormExpired` — the tree's base32 decoder
  discards the trailing bits, so a decode test would over-accept.
