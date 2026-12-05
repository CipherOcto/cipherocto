---
name: vdf-election-module-is-an-uncalled-simulation-that-cannot-verify-itself
description: "The mon::vdf leader-election module has no caller outside itself, its verify ignores the seed and checks one hash, and its simulate produces an evaluation that fails its own verify when iterations is 1. It is documented as a simulation throughout, so nothing currently claims a time-lock it cannot deliver — but the whole module is exported, and an adopter would get an election whose work is unverifiable and whose driver assumes candidates did the computation."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0856
---

# Mission `vdf-election-module-is-an-uncalled-simulation-that-cannot-verify-itself` v1.0

## Status

Open. Found while sweeping for verifiers that return a verdict they never
reached, after `verify_pce` turned out to report `Valid` without verifying
anything.

## The finding

### Nothing calls it

`elect_vdf`, `run_election`, `VdfCandidate` and `VdfEvaluation::verify` have no
reference outside `mon/vdf.rs` itself and the `pub use` in `mon/mod.rs`. The
module is a self-contained, exported placeholder.

### `verify` cannot establish what the type name implies

A verifiable delay function exists to make a computation take a known amount of
sequential time. This one is explicit that it is not that:

```rust
/// A VDF proof (simulated as 32-byte digest; real VDF is a
/// Wesolowski proof).
pub type VdfProof = [u8; 32];

/// Verify a VDF proof: `H(proof) == output` for the
/// simulated VDF. ... (`_seed` is kept for API parity with a
/// real VDF, where the seed is bound into the proof.)
pub fn verify(&self, _seed: &[u8; 32]) -> bool {
    let h = blake3::hash(&self.proof);
    h.as_bytes() == &self.output
}
```

The seed is discarded, so the check is one hash. It proves nothing about
elapsed time and nothing about the seed, which is the entire point of binding a
VDF to an epoch seed.

### `simulate` fails its own `verify` at `iterations == 1`

The proof is recomputed in a second loop whose own comment admits uncertainty
about the boundary. Tracing it:

| `iterations` | `output` | `proof` | `verify` checks  | Result    |
| ------------ | -------- | ------- | ---------------- | --------- |
| 0            | `H^1`    | `seed`  | `H(seed) == H^1` | true      |
| 1            | `H^1`    | `H^1`   | `H(H^1) == H^1`  | **false** |
| 2            | `H^2`    | `H^1`   | `H(H^1) == H^2`  | true      |
| 3            | `H^3`    | `H^2`   | `H(H^2) == H^3`  | true      |

At `iterations == 1` the output loop runs zero times and the proof loop runs
`1..(1-1).max(1)` = `1..1`, also zero times, so both land on `H^1`. The proof
equals the output, and `verify` then compares `H(output)` with `output`, which
is false. A correctly simulated evaluation fails its own verifier.

### The election driver assumes the work was done

`run_election` computes the epoch seed and throws it away:

```rust
let _seed = beacon_seed(governance_id, epoch, previous_seed);
let beacon = beacon_randomness(slash_events);
// Each candidate must compute their VDF against `_seed`. We
// assume they've already done so; this driver just selects
// the winner.
```

No candidate's VDF is verified, so the election selects on values no one
checked.

## Why it matters, and why it is not urgent

Nothing is wrong today, and the module is honest: it says "simulated" in the
type doc, the method doc and the driver comment, and nothing calls it. This is
not the `verify_pce` defect, where a live path returned a verdict and two tests
asserted it.

The exposure is to the next adopter. The module exports a coherent election API
whose `verify` has the signature of a real check, and an adopter wiring it into
a leader election would get: no time-lock, no seed binding, no verification of
candidate work, and an edge case where a valid evaluation is rejected.

## Scope

1. Decide whether this module is a placeholder to delete or a substrate to
   finish. It currently has no consumer, so the case for deleting is the same
   one that removed `DeterministicProofSystem`.
2. If it stays, make `verify` refuse rather than return a verdict it cannot
   support, until a real VDF (Wesolowski or equivalent) is behind it — the same
   rule `verify_pce` and the DPS backends now follow.
3. Fix the `iterations == 1` case, or make `simulate` refuse an iteration count
   it cannot produce a self-consistent proof for.
4. Do not let `run_election` select a winner over unverified candidate work
   without saying so in the type, not only in a comment.

## Acceptance criteria

- Either the module is gone, or no function in it returns a verdict about a
  delay property it does not check.
- `simulate(seed, t).verify(seed)` holds for every `t` the constructor accepts,
  or the constructor refuses the ones it cannot satisfy.
- The election driver's assumption about candidate work is visible in the type
  or the function signature, not only in a comment.

## Why this is filed rather than attempted

Deleting an exported module is a clean break the tree permits, but the module
names an RFC and a future feature, and whether it is a placeholder or a
substrate-in-progress is a question about intent that the code does not answer.
The `iterations == 1` defect is mechanical and could be fixed on its own, but
fixing it inside a module that may be deleted is work that may be thrown away.
