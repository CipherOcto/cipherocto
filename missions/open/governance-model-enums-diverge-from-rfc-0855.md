---
name: governance-model-enums-diverge-from-rfc-0855
description: "Three definitions of GovernanceModel are live and no two of them agree, and none of them matches the RFC they all cite. RFC-0855 §11.1 assigns Centralized=0x0001, Dao=0x0002, Federated=0x0003; octo-governance-core is zero-based (Dao=1); octo-coordinator-types is one-based but swaps Dao and Federated (Dao=0x0003). Each crate has a test pinning its own wrong values. The same crate's EmergencyAuthority is worse: its two non-None variants exist in neither RFC, the RFC's Coordinator and Quorum variants are absent, and None is 0 where the RFC says 0x0003. GovernancePolicy also drops quorum_numerator/denominator and proposal_deadline_epochs and adds issuer/approval_bps. ElectionTally.governance_model is a wire u16, so a Dao tally decodes as Federated on a conformant peer."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0855
    - RFC-0855p-b
    - RFC-0013
---

# Mission `governance-model-enums-diverge-from-rfc-0855` v1.0

## Status

Open. Found while building the reputation-weighted election on the coordinator
substrate: the election's tally carries a governance-model discriminant on the
wire, and checking that field against the RFC showed the field has no canonical
encoding anywhere in the tree.

## The finding

`GovernanceModel` is defined **three times**, and the three definitions
disagree.

The canonical assignment is unambiguous. RFC-0855 §11.1 "Governance
Flexibility":

```rust
#[repr(u16)]
enum GovernanceModel {
    Centralized = 0x0001,
    Dao = 0x0002,
    Federated = 0x0003,
    AiAssisted = 0x0004,
    Autonomous = 0x0005,
}
```

RFC-0013 restates the same values and makes the precedence explicit — its
dependency rule 2 says "RFC-0855 §11 is the source-of-truth for canonical
variant discriminants; RFC-0013 ADDS `#[non_exhaustive]` ... does NOT alter
RFC-0855 §11 semantics", and its goal G5 requires the `repr(u16)` discriminants
unchanged. RFC-0855p-b's own test vector TV-2 agrees, labelling its DAO case
`governance_model: DAO (0x0002)`.

What the tree actually has:

| Definition                                   | Centralized | Dao      | Federated | AiAssisted | Autonomous |
| -------------------------------------------- | ----------- | -------- | --------- | ---------- | ---------- |
| RFC-0855 §11.1 / RFC-0013 / RFC-0855p-b TV-2 | `0x0001`    | `0x0002` | `0x0003`  | `0x0004`   | `0x0005`   |
| `octo-governance-core/src/policy.rs`         | `0`         | `1`      | `2`       | `3`        | `4`        |
| `octo-coordinator-types/src/election.rs`     | `0x0001`    | `0x0003` | `0x0002`  | `0x0004`   | `0x0005`   |

`octo-governance-core`'s doc comment claims the opposite of what it does —
"`#[repr(u16)]` for byte-identical storage per RFC-0855 §11.1: Centralized=0,
Dao=1, Federated=2, AiAssisted=3, Autonomous=4". It is zero-based, so it is not
byte-identical to the RFC it cites. `octo-coordinator-types` is one-based but
transposes `Dao` and `Federated`.

Both wrong assignments are pinned by a passing test, which is why neither has
been caught:

- `octo-network/tests/mon_missions.rs` asserts `Centralized as u16 == 0`,
  `Dao == 1`, `Autonomous == 4`.
- `octo-coordinator-types/src/election.rs` asserts `Federated == 0x0002` and
  `Dao == 0x0003`.
- `octo-coordinator-types/tests/canonical_coordinator_blobs.rs` builds the DAO
  tally with `governance_model: 0x0003, // DAO`.

A test that pins the defect is not evidence the value is right; it is evidence
the value was never compared against the RFC.

### `EmergencyAuthority` is a different divergence, not an offset

The same file diverges in kind rather than in value. RFC-0855 §11.2 and
RFC-0013 both specify:

```rust
#[repr(u16)]
enum EmergencyAuthority {
    Coordinator = 0x0001,
    Quorum = 0x0002,
    None = 0x0003,
}
```

`octo-governance-core/src/policy.rs` implements:

```rust
pub enum EmergencyAuthority {
    None = 0,
    GovernanceCouncil = 1,
    DesignatedRecovery = 2,
}
```

`GovernanceCouncil` and `DesignatedRecovery` appear in **neither** RFC.
`Coordinator` and `Quorum` are **absent**. `None` is `0` where the RFC says
`0x0003`. This is not a renumbering that a mechanical fix resolves: the variant
set itself differs, so the question is whether the two extra variants are
extensions to keep (and where they sit in the extension range) or a
misimplementation to replace.

### `GovernancePolicy` does not carry the specified fields

RFC-0855 §11.2 and RFC-0013 both give `GovernancePolicy` the fields `model`,
`quorum_numerator: u16`, `quorum_denominator: u16`, `proposal_deadline_epochs:
u64`, `emergency_authority`. The implementation has `issuer: String`, `model`,
`emergency_authority`, `quorum_bps: u32`, `approval_bps: u32` — the rational
quorum is replaced by basis points, the proposal deadline is gone, and two
fields are added. The bps form may well be the better shape, but it is not what
the accepted RFCs say.

### Two live types, not one

RFC-0013's goal G3 requires these types be "defined exactly once in substrate;
all consumers `pub use` from core", and its domain table lists
`octo-coordinator-types` / `state.rs` as a "Type re-export from
`octo-network/mon`". Neither is true today. `octo-coordinator-types` defines its
own `GovernanceModel` with a Borsh derive, while `octo-network/src/mon/topology.rs`
carries a mission descriptor whose `governance_model` is the governance-core
type. So one concept, two Rust types, two incompatible encodings.

## Why it matters

`ElectionTally.governance_model` is a `u16` **on the wire**, not a local enum
tag. A DAO election produced by `octo-coordinator-types` emits `0x0003`, which a
conformant peer reads as `Federated`; a `Federated` election emits `0x0002`,
which it reads as `Dao`. Nothing detects this: the value round-trips through
`ElectionTally` as an opaque `u16`, and no test compares it to the RFC.

The cross-crate consequence is worse than the cross-peer one. A mission
descriptor says `Dao` as `1` (governance-core). The election that mission runs
says `Dao` as `3` (coordinator-types). The descriptor and the tally that
describes its own election disagree about which model the mission uses, in the
same process.

This is the class of defect the tree's own layering rules exist to prevent:
`octo-governance-core` is Layer A, "RFC-frozen, semver-major only", and its
stated purpose is to be the one canonical definition. It is currently not
canonical, and it is not even self-consistent with its own RFC.

## Scope

1. Decide the canonical assignment. RFC-0855 §11.1 is the source of truth by
   RFC-0013's own rule 2, so the expected answer is that both crates adopt
   `Centralized=0x0001, Dao=0x0002, Federated=0x0003, AiAssisted=0x0004,
Autonomous=0x0005` — but that is an RFC amendment to a frozen Layer A core,
   so it must be recorded as one.
2. Correct `octo-coordinator-types` to the canonical values, and correct its
   pinning test so it asserts the RFC rather than the implementation.
3. Decide `EmergencyAuthority`: adopt the RFC's `Coordinator`/`Quorum`/`None`
   triple, or keep `GovernanceCouncil`/`DesignatedRecovery` as extension-range
   variants alongside it. Either way `None` must not stay at `0` while the RFC
   says `0x0003`.
4. Decide `GovernancePolicy`'s field set — bps or numerator/denominator — and
   reconcile the RFCs with the implementation in whichever direction the
   amendment goes.
5. Collapse the two `GovernanceModel` types to one, per RFC-0013 G3. This is
   the item that stops the divergence from recurring, and it has a dependency
   question attached: `octo-coordinator-types` needs a Borsh derive that the
   serde-only frozen core does not carry.
6. Update `octo-network/tests/mon_missions.rs` and
   `canonical_coordinator_blobs.rs` to the canonical values, and state in each
   test which RFC line it is pinning so a future divergence is visible at the
   assertion rather than at the value.

## Acceptance criteria

- `GovernanceModel` has one definition, and its discriminants equal RFC-0855
  §11.1 exactly.
- A test asserts the discriminants against the RFC and names the RFC section it
  is pinning.
- `EmergencyAuthority`'s variant set and discriminants are reconciled with
  RFC-0855 §11.2, with any retained extension variants in the extension range
  rather than displacing a canonical one.
- `GovernancePolicy`'s fields match the amended RFC in both directions — no
  field that exists only in code, and none that exists only in the RFC.
- An `ElectionTally` produced by `octo-coordinator-types` and a mission
  descriptor produced by `octo-network` encode the same model as the same
  integer, and a test proves it.

## Why this is filed rather than attempted

Items 1, 3 and 4 are amendments to an accepted RFC and to a Layer A core that
is declared RFC-frozen and semver-major only. Item 5 is a type collapse across
two crates with a derive-availability question attached. Fixing only the
discriminants — the one part with an obvious answer — would leave
`EmergencyAuthority` and `GovernancePolicy` divergent in the same commit and
would change a wire value while a second, larger wire divergence in the same
file stayed open. The decision belongs in RFC-0855 and RFC-0013, not in a
commit.

## Update 2026-12-07 — the election side is now a registry

RFC-0855p-b v1.4 (§R-Registry) replaced the election substrate's closed
`GovernanceModel` enum with an open `GovernanceModelId` + `GovernancePolicy`
registry in `octo-coordinator-types`. Against this mission's scope items:

- **Item 2 (correct `octo-coordinator-types` to the canonical values)** — done.
  The enum is gone; the canonical ids are `GovernanceModelId` constants carrying
  RFC-0855 §11.1's values.
- **Item 5 (collapse the two types)** — **still open, and now better
  characterised.** The election substrate no longer defines a closed enum at all,
  so the remaining divergence is that `octo-governance-core` still defines its
  own `#[non_exhaustive]` enum for the same concept. The discriminants agree, so
  the wire divergence this mission described is closed; two Rust types remain.

Two facts found while doing it, which change the cost of item 5:

1. `octo-governance-core` derives serde only, while `ElectionTally` is Borsh. A
   shared type needs a manual Borsh impl, not a derive.
2. **`octo-network/src/mon/quadratic.rs` is a third election path** — a
   quadratic-voting election that matches **exhaustively** on the closed enum
   (`GovernanceModel::Centralized => None`, and so on). Collapsing the enum onto
   an open id forces that file to resolve models through a registry and fail
   closed on an unknown one. That is the correct outcome, and it is a real change
   to a second election implementation rather than a type swap.

So item 5 is not "delete one duplicate". It is "convert `octo-governance-core`'s
enum to an open id, give it a Borsh impl, and port `mon/quadratic.rs` onto a
registry". That remains an RFC-0855 / RFC-0013 amendment, as this mission
already says.
