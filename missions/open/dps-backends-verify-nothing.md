---
name: dps-backends-verify-nothing
description: "The Deterministic Proof Substrate's two backends and the PCE bridge in front of them could not verify anything, and said yes anyway. Both DPS backends returned Ok(true) for any proof of at least 32 bytes carrying the right system id, and the PCE bridge returned Ok(true) for every non-empty blob across all eight proof system ids — six of which have no implementation in the tree. They now refuse with a typed error. What is still open is whether this module gets a real verifier or is removed."
metadata:
  node_type: mission
  type: decision
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0854
    - RFC-0859
---

# Mission `dps-backends-verify-nothing` v1.0

## Status

Open. The forgery is closed; the module's fate is not decided.

## What was wrong

Three functions answered "is this proof valid?" without checking anything.

| Site                                                         | What it returned | For what input                           |
| ------------------------------------------------------------ | ---------------- | ---------------------------------------- |
| `crates/octo-network/src/dps/backends/stark.rs` `verify`     | `Ok(true)`       | any proof of ≥32 bytes with the STWO id  |
| `crates/octo-network/src/dps/backends/plonk.rs` `verify`     | `Ok(true)`       | any proof of ≥32 bytes with the PLONK id |
| `crates/octo-network/src/dot/pce/verify.rs` `verify_via_dps` | `Ok(true)`       | any non-empty blob, for all eight ids    |

The DPS backends' `prove` is a fixture too: it hashes its inputs and returns a
blob that is 32 bytes of hash followed by zeroes. So the round trip
`prove` → `verify` returned `Ok(true)`, and a fixture prover agreeing with a
fixture verifier looked like a passing proof system.

`verify_via_dps` was the wider of the two lies. It accepts eight proof system
ids and returned `Ok(true)` for all of them, while the tree has implementations
for two — and for those two, the backend it was bridging to had no verifier
either.

## What landed

All three sites now refuse with a typed error rather than a verdict:
`DpsError::NoVerifierWired { system_id }` in the DPS layer and
`PceError::NoVerifierWired(u16)` at the bridge. Both are deliberately distinct
from the existing "verification failed" and "invalid signature" variants and
from `Ok(false)`, because those are verdicts **about a proof** and this is a
statement **about the verifier**. A caller that cannot tell the three apart
reads an unverifiable proof as a valid one, or as a forged one, and both
readings are wrong.

The shape checks that produced `Ok(false)` in the DPS backends were removed with
the verdicts: with no verifier behind them, an empty proof and a well-formed
one were both unverifiable, and saying "false" for the first asserted something
about the proof the backend had no way to know. The two checks that remain in
`verify_via_dps` — unknown system id, empty blob or empty public inputs — are
refusals rather than verdicts, and hold regardless of what verifier eventually
lands behind the bridge.

## Why this was not a live hole, and why it was still worth closing

No production caller reaches any of the three today. The evidence is a
tree-wide search for callers: the only hits are the modules' own tests, the
`pub use` re-export, and `crates/octo-network/src/dot/pce/verify.rs`'s own
comment recording an intent to wire the DPS pipeline in. That intent is what
made this a landmine with a scheduled victim rather than dead code: the first
caller would have inherited "yes" for arbitrary bytes.

The tree's own discipline settles the direction. A verifier that returns `true`
for a blob it did not check is not a stub, it is a forgeable assertion, and the
tree is pre-production with no compatibility obligation to a fleet that does not
exist. So the refusal is not a compatibility break; it is the removal of a
claim the code was never entitled to make.

## What is still open

Two outcomes, and the choice between them is not derivable from the tree.

1. **Wire a real verifier.** The tree has a working STWO path — see
   `docs/architecture/zk-stwo-cairo-executable-recipe.md` — and it is not this
   module. Landing it here means replacing the body of `verify` in each backend
   and giving `verify_via_dps` a real dispatch over the `VerifierRegistry`,
   which the bridge's comment already anticipates.
2. **Remove the module.** `octo_network::dps` is a second proof abstraction
   alongside the real STWO path. The tree's rule against parallel abstractions
   argues for deleting it rather than repairing it, and the 1972 lines include
   `envelope.rs`, `recursive.rs` and `witness.rs`, whose value is independent of
   the backends and would need measuring before anything is deleted.

What must not happen is the middle option that produced this defect: a fixture
that keeps the API and returns a verdict. A backend that cannot verify either
refuses or does not exist.

## Acceptance criteria

- A real verifier lands behind `verify` in both backends, or the backends are
  removed along with `verify_via_dps`'s dispatch.
- If the module stays, no function in it returns a verdict it did not compute.
- If the module goes, the callers of `envelope.rs`, `recursive.rs` and
  `witness.rs` are measured first, and nothing outside the module breaks.
