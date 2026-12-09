---
name: pce-pipeline-has-no-verifier-behind-its-refusal
description: "The proof-carrying-envelope pipeline now refuses instead of returning a verdict it never reached, but nothing is wired behind the refusal. The tree has a real STWO verifier at crates/zk-vendor/stwo-sys that this pipeline does not use, verify_via_dps has no caller anywhere, and six of the eight proof-system ids the envelope can name have no implementation in the tree at all. The refusal is honest and the gap is now visible rather than hidden behind a Valid that no proof earned."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0859
    - RFC-0854
---

# Mission `pce-pipeline-has-no-verifier-behind-its-refusal` v1.0

## Status

Open. The pipeline's verdict was closed in commit `c2ef1d73`: `verify_pce`
returned `VerificationResult::Valid` after structural checks only, with no proof
ever verified, and now returns `PceError::NoVerifierWired`. What remains is the
verifier that refusal is waiting for.

## Correction — what has landed since this was filed (2026-12-09)

Checked against `8bd26ef43`. **Nothing in this mission has landed, and the
mission is still accurate.** The note is recorded so a reader can see that the
open work is the same open work, not because anything changed.

**Claims re-verified as still true.**

- `verify_pce` still refuses rather than answering:
  `crates/octo-network/src/dot/pce/verify.rs:78` returns
  `Err(PceError::NoVerifierWired(pce.proof_system_id))` after the five
  structural refusals, and its doc (`:22-40`) says why.
- `verify_via_dps` is gone — no definition, no test, no re-export anywhere under
  `crates/`.
- A real verifier exists and is still unwired:
  `crates/zk-vendor/stwo-sys/src/lib.rs:653` `stwo_verify` (with
  `stwo_prove_from_casm` at `:467` and `stwo_prove` at `:587`). Nothing in
  `crates/octo-network/src/dot/pce/` references `stwo`.
- Eight proof-system ids exist: `crates/octo-network/src/dot/pce/proof_type.rs:6-23`.

**What remains open.** Scope items 1 and 2 — wire the STWO verifier behind step
5, and decide the ids that have no implementation.

**Not verified.** The claim that "six of the eight ids have no implementation
anywhere in the tree". I confirmed that `verify_pce` has no backend dispatch at
all and that no verifier module for `RiscZero`/`SP1`/`Winterfell`/`Halo2`/
`Groth16`/`Cairo` exists under `crates/octo-network/src/dot/pce/`; I did not
survey the whole tree for a partial implementation elsewhere.

## The finding

`verify_pce` is the live verification path for a proof-carrying envelope. Its
documented pipeline ends at step 5, "verify proof against public_input_root",
and that step was a TODO returning `Valid`. Every check before it is a
refusal — blob size, system id, commitment, Merkle root, empty blob — and none
says anything about whether a proof is valid. The commitment is computed over
the prover's own blob and the root is compared against inputs the caller
supplies, so an envelope carrying arbitrary bytes with a self-consistent
commitment and root passed everything.

Two tests encoded it. The end-to-end scenario passed the literal ASCII string
`b"STWO proof bytes v1"` as the proof blob and asserted `Valid`; the unit test
did the same with five arbitrary bytes. Both now assert the refusal.

That is the rule the DPS backends were removed for: a verifier that cannot
verify refuses or does not exist, and never returns a verdict. The refusal is
now correct, and the remaining work is what it is waiting for.

## What the tree has

| Question                                     | What the tree has                                                                                 |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Is there a real verifier anywhere?           | **Yes.** `crates/zk-vendor/stwo-sys` is a real STWO verifier.                                     |
| Does the PCE pipeline use it?                | **No.** Nothing wires it behind `verify_pce`.                                                     |
| Does `verify_via_dps` have a caller?         | **No.** Its only references are its own definition, its own tests, and the `pub use` in `mod.rs`. |
| Do all eight proof-system ids have backends? | **No.** Six have no implementation anywhere in the tree.                                          |

So there are two separate things here, and they should not be conflated.

`verify_via_dps` was a function that refused every input and was called by
nothing. **It is now removed**, together with its five tests and its re-export.
That is the same shape `DeterministicProofSystem` was removed for: a function
with no implementation behind it and no consumer in front of it is a parallel
abstraction, not an extension point. With `verify_pce` carrying the honest
refusal itself, a second refusing bridge beside it had no job.

The `dps` module itself stays — it has a real consumer in
`porelay/aggregation.rs`, which uses the recursive aggregator and the suite
types. Only the bridge went.

The pipeline itself is not removable — it is the live path — and it needs a
verifier behind step 5.

## Scope

1. Wire the real STWO verifier at `crates/zk-vendor/stwo-sys` behind
   `verify_pce` step 5, so an envelope naming `ProofSystemId::STWO` gets a
   verdict rather than a refusal.
2. Decide the six ids with no implementation. Either refuse them explicitly at
   the id check — which is what `UnsupportedSystem` already means and is
   arguably what step 1 should have done — or implement them. Naming a system
   the tree cannot verify as "supported" is the confusion that let a structural
   pipeline answer for all eight.
3. ~~Decide whether `verify_via_dps` lives.~~ **Decided: it does not.** Removed —
   see §What the tree has.
4. Keep the structural refusals. They hold regardless of what verifier lands,
   and removing them would trade a correct refusal for a wrong verdict.

## Acceptance criteria

- An envelope naming STWO and carrying a real STWO proof verifies, and one
  carrying bytes that are not a proof is refused.
- No proof-system id is accepted by step 1 unless a verifier exists for it.
- No function in this module returns a verdict that no verifier reached.
- `verify_via_dps` is gone. **Met.**

## Why this is filed rather than attempted

Wiring the verifier is implementation and is not blocked on a decision. What is
owed first is the shape of the wiring: `verify_pce` takes
`public_inputs: &[[u8; 32]]` and compares a Merkle root, while a STWO verifier
wants the statement's public inputs in its own encoding, so the boundary between
"the envelope's Merkle commitment to inputs" and "the inputs the verifier
checks" has to be specified rather than guessed. That boundary is an RFC-0859
question, and item 2 is an RFC-0854 question about what a named system id
promises.
