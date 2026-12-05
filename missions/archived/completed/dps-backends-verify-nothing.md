---
name: dps-backends-verify-nothing
description: "CLOSED — the Deterministic Proof Substrate's two backends and the PCE bridge in front of them could not verify anything and said yes anyway. Both DPS backends returned Ok(true) for any proof of at least 32 bytes carrying the right system id, and the PCE bridge returned Ok(true) for every non-empty blob across all eight proof system ids, six of which have no implementation in the tree. The backends were first made to refuse, then removed: nothing outside their own directory referenced them, and the tree already carries a real STWO verifier. The bridge refuses."
metadata:
  node_type: mission
  type: decision
  created: 2026-12-05T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0854
    - RFC-0859
---

# Mission `dps-backends-verify-nothing` v1.1

## Status

Closed. The forgery is closed and the module's fate is decided: the backends
are gone.

## What was wrong

Three functions answered "is this proof valid?" without checking anything.

| Site                               | What it returned | For what input                           |
| ---------------------------------- | ---------------- | ---------------------------------------- |
| the STARK backend's `verify`       | `Ok(true)`       | any proof of ≥32 bytes with the STWO id  |
| the PLONK backend's `verify`       | `Ok(true)`       | any proof of ≥32 bytes with the PLONK id |
| `verify_via_dps` in the PCE bridge | `Ok(true)`       | any non-empty blob, for all eight ids    |

The backends' `prove` was a fixture too: it hashed its inputs and returned a
blob that is 32 bytes of hash followed by zeroes. So the round trip
`prove` → `verify` returned `Ok(true)`, and a fixture prover agreeing with a
fixture verifier looked like a passing proof system.

`verify_via_dps` was the wider of the two lies. It accepted eight proof system
ids and returned `Ok(true)` for all of them, while the tree had implementations
for two — and for those two, the backend it was bridging to had no verifier
either.

## What landed, in order

**The refusal.** All three sites were first made to refuse with a typed error
rather than a verdict: `NoVerifierWired` in the DPS layer and in the PCE layer,
each deliberately distinct from the existing "verification failed" and
"invalid signature" variants and from `Ok(false)`. Those are verdicts **about a
proof**; this is a statement **about the verifier**. A caller that cannot tell
the three apart reads an unverifiable proof as a valid one, or as a forged one,
and both readings are wrong. The backends' shape checks went with the verdicts:
with no verifier behind them, an empty proof and a well-formed one were both
unverifiable, and saying "false" for the first asserted something about the
proof the backend had no way to know.

**The removal.** The measurement then made the refusal the wrong resting place.

| What was removed                       | Consumers outside its own directory |
| -------------------------------------- | ----------------------------------- |
| the two backends                       | none                                |
| `BackendRegistry` and `select_backend` | none                                |
| the `DeterministicProofSystem` trait   | none — only its own mock test       |

Nothing in `dps` referenced them either: `envelope.rs`, `recursive.rs`,
`witness.rs`, `verifier.rs` and `suite.rs` are independent of the backends, and
the module's own integration test exercises commitment verification and
recursive aggregation without touching a backend.

A trait with no implementation and no consumer is not an extension point. It is
a second proof-system abstraction, and the tree already carries a real STWO
verifier at `crates/zk-vendor/stwo-sys` with a documented recipe in
`docs/architecture/zk-stwo-cairo-executable-recipe.md`. Keeping a stub-shaped
trait would invite a second STWO integration rather than a first one. RFC-0854
§3's Phase 2 stays unimplemented, which is what it always was — the stubs only
made it look otherwise.

## Why this was not a live hole, and why it was still worth closing

No production caller reached any of the three. The evidence is a tree-wide
search for callers: the only hits were the modules' own tests, the `pub use`
re-export, and the PCE bridge's own comment recording an intent to wire the DPS
pipeline in. That intent is what made this a landmine with a scheduled victim
rather than dead code — the first caller would have inherited "yes" for
arbitrary bytes.

The tree's own discipline settles the direction. A verifier that returns `true`
for a blob it did not check is not a stub, it is a forgeable assertion, and the
tree is pre-production with no compatibility obligation to a fleet that does not
exist. Neither the refusal nor the removal is a compatibility break; both remove
a claim the code was never entitled to make.

## What remains in `dps`

The part with consumers: commitment-carrying envelopes, the verifier registry,
recursive aggregation, and the witness shapes. `porelay::aggregation` is the
only in-crate consumer, and the PCE bridge is the only other. A real backend
belongs on the existing STWO path, not on a resurrected trait.

`verify_via_dps` still refuses every proof system the tree can name, which is
correct: there is nothing behind it to produce a verdict. The two checks it
keeps — unknown system id, empty blob or empty public inputs — are refusals
rather than verdicts, and hold regardless of what verifier eventually lands.
