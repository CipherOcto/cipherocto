---
name: pce-pipeline-has-no-verifier-behind-its-refusal
description: "The proof-carrying-envelope pipeline now refuses instead of returning a verdict it never reached, but nothing is wired behind the refusal. The tree has a real STWO verifier at crates/zk-vendor/stwo-sys that this pipeline does not use, verify_via_dps has no caller anywhere, and six of the eight proof-system ids the envelope can name have no implementation in the tree at all. RFC-0859 v2.1.0 now specifies the boundary this mission was waiting for: the PceBackend trait, the PceStatement, the STWO statement binding and VK encoding, and the VerifierEntry.backend field. Amended 2026-12-24 to carry that specified boundary."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-05T00:00:00.000Z
  v: "1.1"
  depends_on:
    - RFC-0859
    - RFC-0854
    - RFC-0854p-a
---

# Mission `pce-pipeline-has-no-verifier-behind-its-refusal` — CLAIMED 2026-12-24

## Status

Implemented (2026-12-24). The pipeline's verdict was closed in commit `c2ef1d73`: `verify_pce`
returned `VerificationResult::Valid` after structural checks only, with no proof
ever verified, and now returns `PceError::NoVerifierWired`. What remains is the
verifier that refusal is waiting for.

The RFC-0859 v2.1.3 boundary, `verify_pce` step 5 dispatch, the STWO FFI
entry point and the STWO adapter in the Layer E crate `octo-pce-stwo` are in
the tree. The real `stwo_verify_pce` cdylib path was not compiled or run in
this environment: `stwo-sys` is nightly-only and no library artifact or
`CIPHEROCTO_STWO_LIB` is present, so only the injected-verifier mapping and
the `octo-network` dispatch are exercised by tests.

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

## Amendment 2026-12-24 — the boundary this mission was waiting for

RFC-0859 v2.1.0 (now v2.1.3) specifies the boundary the original mission named
as owed first:

- §5.6 defines `PceBackend` (`verify_proof`, `verify_aggregate`),
  `PceStatement { proof_system_id, execution_model, public_inputs }`, the
  normative binding order, the deterministic/catch-unwind rule, and the STWO
  adapter obligations including the new FFI entry point returning codes
  `0 = Valid`, `1 = MalformedProof`, `2 = Invalid`, `3 = StatementMismatch`,
  `4 = internal/panic`.
- §5.6.1 fixes the STWO verification-key encoding (DCS field ids 1–3) that the
  adapter decodes; the VK's distribution lifecycle is RFC-0854p-a.
- §10 adds `VerifierEntry.backend` to the registry so step 5 can call the
  backend.
- §5.2 step 5 defines the dispatch: a `Recursive` PCE decodes `proof_blob` as
  the canonical `AggregatedProof` and calls `verify_aggregate`; every other
  model calls `verify_proof` with the canonical statement. `binding_leaf` is
  checked in step 4 and is not a proof input.
- §3.3 answers the old item 2: all eight allocated ids are known to step 1, and
  step 5 refuses an entry with no backend with `NoVerifierWired`. The capability
  table and proof-type routing are mission `0859b-pce-capabilities-and-proof-routing`.

## Scope

1. Implement `PceBackend` and `PceStatement` in the PCE module per §5.6, with
   the default `verify_aggregate` returning
   `Err(PceError::NoVerifierWired(id))`, and add the `backend` field to
   `VerifierEntry` (§10).
2. Wire `verify_pce` step 5 per §5.2: look up `entry = registry.lookup(...)`
   and refuse `NoVerifierWired` when the entry or its backend is absent; for a
   `Recursive` PCE decode `proof_blob` via the §7.1.1 codec, require
   `agg.aggregation_system == pce.proof_system_id` (else `StatementMismatch`),
   and call `entry.backend.verify_aggregate`; otherwise build `PceStatement`
   and call `entry.backend.verify_proof`. Never return `Valid`/`Invalid`
   unless a wired backend reached that verdict.
3. Add the STWO FFI entry point in `crates/zk-vendor/stwo-sys/src/lib.rs`
   receiving `(proof_blob, statement_bytes, verification_key_bytes)`, doing
   parse, binding and `verify_cairo::<Blake2sMerkleChannel>` inside the
   cdylib, catching unwinding panics at the boundary and returning the §5.6
   codes. Do not change the existing `stwo_verify` capability path or the
   `zk_verifier` path.
4. Add the STWO adapter in `octo-network` that maps the codes,
   decodes the §5.6.1 VK (malformed -> `MalformedProof("malformed STWO
verification key")`), parses the proof JSON (parse failure ->
   `MalformedProof("invalid STWO proof JSON")`), runs the §5.6 binding checks
   in their normative order (program identity, then public inputs, then system
   and model) before calling `verify_cairo`, and maps a verification error or
   caught panic to `Invalid`. STWO's `verify_aggregate` keeps the trait default
   `NoVerifierWired(0x0001)`.
5. Keep the structural refusals, and keep `verify_via_dps` removed.
   `MAX_PROOF_BLOB_SIZE`, `MAX_PUBLIC_INPUTS` and the canonical codecs belong to
   `0859c-pce-canonical-codecs-and-bounds`; the capability table, proof-type
   routing and `validate_structure` belong to
   `0859b-pce-capabilities-and-proof-routing`; the DOM admission hook belongs
   to `0859d-dom-proof-admission-hook`.

## Acceptance criteria

- [x] `PceBackend`, `PceStatement` and `VerifierEntry.backend` exist per
      §5.6 and §10; the default `verify_aggregate` is `NoVerifierWired`.
- [ ] `verify_pce` step 5 dispatches exactly as §5.2 states, and an envelope
      naming STWO with a real proof verifies while a non-proof blob is refused.
      Dispatch is met and tested with an injected verifier; real-proof verification
      is unverified because the `stwo-sys` cdylib is unavailable here.
- [x] The STWO cdylib entry point performs parse, binding and `verify_cairo`,
      catches panics, and returns codes 0–4; the adapter maps them and decodes
      the §5.6.1 VK.
- [x] No proof-system id is returned a verdict without a wired backend; an
      unwired id is `NoVerifierWired` at step 5, not a step 1 refusal.
- [x] `verify_via_dps` is gone. **Met.**

## Why this was filed, and why the boundary is no longer missing

Wiring the verifier was not blocked on a decision; what was owed first was the
shape of the wiring — the boundary between the envelope's Merkle commitment to
inputs and the statement a STWO verifier checks. That boundary is now specified
in RFC-0859 §5.6 (v2.1.0), so this mission can be implemented from the RFC
rather than guessed. The proof-system-id decision is answered by §3.3 and §5.2
(`NoVerifierWired` for an allocated id with no backend) and is carried by mission
`0859b-pce-capabilities-and-proof-routing`.

## Claimant

@mmacedoeu
