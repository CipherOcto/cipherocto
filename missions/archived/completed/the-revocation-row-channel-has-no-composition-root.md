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

**Closed (2026-12-06) — the composition root has landed** in
`crates/octo-network/src/sync/composition.rs`, which is the one root this
mission and `nothing-composes-a-sync-session-and-a-holder-registry` both named.
That mission's criteria are discharged by the same root, as the relationship
section requires of whoever lands first.

**The status this mission carried before the root landed, kept as the record:**
created by RFC-0957-A2's **Condition 2** on 2026-12-06, with AC1 and AC7 unchecked.

**What landed against the three items.**

1. **The composition root.** `open_replicating_registry` opens the registry's
   file with the sync, builds the session, and attaches the freshness source;
   the row channel is the session's, and the gates compose two nodes through it.
2. **A node that cannot sync refuses authoritative answers.**
   `open_unsynced_registry` builds a registry answering `Unknown`, so
   `authoritative_record()` yields nothing. **R16 is enforceable** — and the
   remaining exposure is named: a caller that bypasses the root still gets a
   registry that answers `Authoritative`. **No code outside tests constructs a
   registry today** (checked: the wallet node's `sample_registry` and the
   wallet's two `open_in_memory` sites are inside `#[cfg(test)]`), so nothing
   violates R16 through them now.
3. **AC1's measurement is made at the mechanism's level and not beyond it.**
   `a_revocation_on_one_node_reaches_the_other_through_the_composed_root`
   measures the delivery inside the thirty-second window over two in-process
   nodes. **The configured-peer-set measurement is not made**, and an unmeasured
   metric is `null`, never `0`.

**A defect this work found and fixed.** The first composed delivery failed:
`SyncSessionManager::apply_wal_tail` treated a permanently inapplicable entry —
the writer's node-local tracker rows, which R30 requires the reader to consume —
as a batch-stopping failure, so nothing behind them could be delivered. The
session now consumes the entry and continues. **Without this, the composition
root would have landed and revocation delivery would still have been
impossible.**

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

## Scoped against the tree — the layer question has an answer, and it is `octo-network`

**1. No production crate depends on both halves today.** `octo-ident-storage` is
depended on by `octo-wallet`, `octo-wallet-node` and
`octo-capability-issuer-node`; `octo-sync` is depended on by `octo-network` (and
by the `sync-e2e-tests` harness). **The two sets do not intersect.** So a
composition root needs exactly **one** new dependency edge, and the choice is
between two directions — not an open design question.

**2. `octo-network` is the owner, and the layer model already says so.** Its own
`Cargo.toml:35-36` records that it sits "above `octo-ident` and `octo-sync` —
neither of which can depend on this crate". It already depends on `octo-sync`
and already owns the session half (`src/sync/mod.rs`, `src/sync/dgp_integration.rs`,
`src/porelay/registry.rs`). **Adding `octo-ident-storage` to it is a downward
edge and therefore layer-legal.** The sibling mission
`nothing-composes-a-sync-session-and-a-holder-registry` left this open — "a
third crate that owns both is the alternative the layer model points at" — and
**that third crate already exists and already owns half of it.**

**3. Every session construction under `crates/` is inside `#[cfg(test)]`, and
that is now verified rather than asserted.** `crates/octo-network/src/sync/mod.rs:217`
guards the constructions at `:238` and `:287`; `dgp_integration.rs:357` guards
`:368`; `porelay/registry.rs:144` guards `:223` and `:269`. The only non-test
session is `sync-e2e-tests/stoolap-node/src/main.rs:138`, a harness binary that
builds no registry. So "no production node has a freshness source" is a fact
about the tree, not an inference.

**4. The composition is one call, and the signature says so.**
`octo_sync::freshness::for_session(session: &SyncSessionManager) -> HeldStateFreshness`
takes a session and returns the source a registry is built with. There is no
second argument to get wrong. The wiring is: build the session, call
`for_session`, build the registry with the result.

**5. `advertisement_path` defaults to `None`, which is where the restart
hazard lives.** `SyncConfig::advertisement_path` is `Option<PathBuf>` and
defaults to `None` (`octo-sync/src/config.rs:78,107`), with
`with_advertisement_path` (`:138`) as the setter. A node that wires the gate
without setting it has no persisted advertisement record, so after a restart it
cannot read its own record — and the sibling mission records that a node which
cannot read its own record must not start as if it had none.

**6. The fail-open default is the decision the composition root must own, and
nothing below it can.** A registry built without a freshness source answers
`Authoritative`. That is right for a node that replicates nothing and wrong for
one that does, and **the composition root is the only place that knows which
kind of node it is building.** This is the one item in the mission that cannot
be discharged by wiring alone.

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

- [x] A revocation committed on node A reaches node B, and B's `lookup_active`
      refuses the capability, within the G4 window — **over two composed nodes
      in one process**, which is the mechanism's latency and not a configured
      peer set.
- [x] B holds the revocation event row, and B's **holder record** carries no
      revocation state at all.
- [x] A node that cannot sync refuses to serve authoritative answers.
- [ ] AC1 and AC7 are both checked, with the measurement recorded. **AC7 is
      checked; AC1 is not**, and the reason is the measurement half alone: the
      configured-peer-set delivery is unmeasured, and an unmeasured metric is
      `null`, never `0`.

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

## Superseded by the landing — which present-tense claims above are now false

This section is appended rather than inserted, so the record of what the mission
was filed against stays readable and no baselined lint finding shifts. **The
Status block above is the authority; four claims in the body describe the tree
before `composition.rs` existed and are false of it now.**

1. **"Nothing composes it"** and **"no composition root opens the registry's
   file with the sync"** — `open_replicating_registry` does exactly that, and the
   row channel is the session's.
2. **"No production crate depends on both halves today"** and **"the two sets do
   not intersect"** — `octo-network` now declares `octo-ident-storage`, the one
   downward edge this mission said was needed, with its rationale in the
   manifest.
3. **"R16 is violated by every node"** — R16 is now enforceable rather than
   unmet: a node that cannot sync answers `Unknown` and never yields an
   authoritative record. The remaining exposure is narrower and is named in the
   Status block — a caller that bypasses the root still gets a fail-open
   registry, and no code outside tests does that today.
4. **"AC1 is unmet"** — the mechanism half is measured over two composed nodes
   in one process. The **configured-peer-set** half remains unmeasured, and an
   unmeasured metric is `null`, never `0`; AC1 stays unchecked for that reason
   alone.

The scoping in §Scoped against the tree is **not** withdrawn — it is what chose
`octo-network` as the owner, and the layer argument it made is the argument the
manifest now carries. What is withdrawn is the present tense.
