---
name: the-revocation-row-channel-has-no-composition-root
description: "RFC-0957-A2's AC1 — a revocation on node A reaches node B — is unmet because nothing composes the registry's row channel in production. octo-sync is a dev-dependency, no composition root constructs the sync over the registry's file, and no deployed path delivers a revocation to a peer. R16 is an unconditional MUST that every node therefore violates, and no node may claim its answers are authoritative. This mission builds the composition root AC1 and AC7 require."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-06T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0957-A2
    - RFC-0977
    - RFC-0978
---

# Mission `the-revocation-row-channel-has-no-composition-root` v1.0

## Status

Open. Created by RFC-0957-A2's **Condition 2** when that RFC was accepted on
2026-12-06. AC1 and AC7 are both unchecked and both depend on this.

## The gap

RFC-0957-A2's R14 names the registry's own row channel as the route: a
revocation is a row, and the writer's WAL carries it to the peer set. The channel
is implemented. **Nothing composes it.** `octo-sync` is a dev-dependency, no
composition root opens the registry's file with the sync, and no deployed path
delivers a revocation to a peer.

Two consequences, both recorded rather than hidden:

- **AC1 is unmet.** A revocation on node A does not reach node B, because no path
  carries it. The criterion is measured against RFC-0957-A1's G4 metric — every
  peer in the configured peer set within 30 seconds of the writer's commit.
- **R16 is violated by every node.** R16 is an unconditional MUST: a node that
  holds the registry and serves requests against it MUST open the registry's file
  with the sync, and a node that cannot sync MUST NOT serve authoritative
  answers. Since no composition root exists, **every node that answers today
  answers without the sync** (D11, AC7).

R16 was deliberately kept unconditional. A conditional form — "when the row
channel is implemented" — would make the rule vacuous the moment a composition
root appeared, and the requirement has to survive its own discharge.

## What this mission must do

1. Build the **composition root** that opens the registry's file with the sync
   and wires the row channel to the configured peer set.
2. Make a node that cannot sync **refuse authoritative answers**, so R16 becomes
   enforceable rather than merely unmet. A node that cannot tell whether it
   opened the file with the sync cannot enforce R16 at all — that assumption is
   recorded in RFC-0957-A2 §13 and must be discharged here.
3. Measure AC1 against RFC-0957-A1's G4 metric. An unmeasured metric is `null`,
   never `0`.

## Acceptance

- A revocation committed on node A reaches node B, and B's `lookup_active`
  refuses the capability, within the G4 window.
- B holds the revocation event row, and B's **holder record** carries no
  revocation state at all.
- A node that cannot sync refuses to serve authoritative answers.
- AC1 and AC7 are both checked, with the measurement recorded.

## Relationship to `nothing-composes-a-sync-session-and-a-holder-registry`

**This mission and `nothing-composes-a-sync-session-and-a-holder-registry` name
the same missing thing: one composition root that opens the registry's file with
the sync.** They were written a day apart from different directions — that one
from mission `0977c`'s freshness gate on 2026-12-05, this one from RFC-0957-A2's
Condition 2 on 2026-12-06 — and neither referenced the other. The overlap is
exact at the seam both name: `octo-sync` is a dev-dependency of
`octo-ident-storage` (`crates/octo-ident-storage/Cargo.toml:72`, under
`[dev-dependencies]` which starts at `:65`), nothing constructs the session
outside a test, and RFC-0977's Rule F7 is violated by every node that answers.

**They are two views of one root, not two roots.** This mission's emphasis is
**revocation delivery** — AC1 measured against RFC-0957-A1's G4 window, and R16
becoming enforceable. That mission's emphasis is the **freshness source** —
`for_session`, the persisted advertisement path, and the fail-open default that
is right for a node that replicates nothing and wrong for a node that does. A
single composition root satisfies both, and **landing two roots is the failure
mode**: each would carry its own idea of which node kinds replicate, and the
second would silently reopen the fail-open decision the first had settled.

**Whoever lands first owns both.** If this mission lands, it must also discharge
that mission's criteria — the advertisement record is persisted so a restart does
not deny every capability verification, and the fail-open rule is stated at the
composition root rather than in prose — and that mission should then record that
its criteria are met by this root rather than build a second. If it lands first,
the same applies in reverse. **Neither mission is complete on its own terms
while the other's criteria are unchecked.**

## References

- RFC-0957-A2 §3.5 (R14, R16), §4 (D11), §5 (AC1, AC6, AC7), §10 Condition 2
- RFC-0957-A1 — the G4 convergence metric AC1 is measured against
- RFC-0977 — the propagation model, and its Rule F7 on authoritative answers
- RFC-0978 — the replicated apply contract the channel runs over
