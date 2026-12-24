---
name: 0859c-pce-canonical-codecs-and-bounds
description: "Implements the RFC-0859 v2.1.0 wire bounds and canonical codecs that are specified and not shipped. The shipped tree keeps MAX_PROOF_BLOB_SIZE at 1_048_576 and encodes field 5 with dcs_serialize_bytes instead of the RFC-0127 Blob; it has no MAX_PUBLIC_INPUTS constant, no IntentProofAttachment canonical DCS codec, no AggregatedProof canonical DCS codec, and verify_structure only bounds aggregated_blob against the whole blob constant instead of the total-encoding bound with ProofBlobTooLarge at limit 16_777_150 minus 32 times proof_count."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0859
    - RFC-0854
    - RFC-0126
    - RFC-0127
---

# Mission `0859c-pce-canonical-codecs-and-bounds` — CLAIMED 2026-12-24

## Status

Claimed (2026-12-24). The RFC-0859 v2.1.0 amendment is specified; nothing here is shipped.

## RFC

RFC-0859 (Networking): Proof-Carrying Envelopes (PCE) — Draft (v2.1.3),
§2.2, §6.3, §7.1.1, §7.3.

## Dependencies

Missions that must be completed before this one:

- None. This mission supplies the constants `0859b` and `0859d` read.

RFC dependencies: RFC-0859 (Draft), RFC-0854, RFC-0126, RFC-0127.

## Scope

1. **PCE bounds (§2.2).** Raise `MAX_PROOF_BLOB_SIZE` to `16_777_216` and add
   `MAX_PUBLIC_INPUTS = 1024` in the PCE module root. Update the shipped bound
   tests that still assert `1_048_576`. Encode field 5 (`proof_blob`) with the
   RFC-0127 DCS `Blob` (`[u32_be length][bytes]`) in the PCE canonical codec,
   reject a declared length above `MAX_PROOF_BLOB_SIZE` before allocating,
   and keep the 455-byte parentless / 487-byte parent-present framing and the
   schema-driven field 1–8 decoder rules (unknown/out-of-order field id,
   trailing bytes, bad option tag).
2. **`IntentProofAttachment` codec (§6.3).** Add
   `to_canonical_dcs_bytes()` and `from_canonical_dcs_bytes(bytes)` for field
   ids 1–5 in declared order: `intent_id` (32 raw bytes), `proof_type`
   (`u16` big-endian), `proof_commitment` (32 raw bytes), `proof_blob`
   (RFC-0127 `Blob`), `public_inputs` (`DVEC<32-byte>`, `count <=
MAX_PUBLIC_INPUTS`). The encoder refuses oversized `proof_blob` with
   `ProofBlobTooLarge` and more than `MAX_PUBLIC_INPUTS` inputs with
   `MalformedProof("public_inputs exceed MAX_PUBLIC_INPUTS")`. The decoder
   rejects unknown or out-of-order field ids, trailing bytes, truncated or
   over-long fixed fields, a blob length above `MAX_PROOF_BLOB_SIZE`, and a
   `public_inputs` count above `MAX_PUBLIC_INPUTS`; decoding does not run
   `validate`. Add the round-trip test.
3. **`AggregatedProof` codec (§7.1.1).** Add `to_canonical_dcs_bytes()` and
   `from_canonical_dcs_bytes(bytes)` for field ids 1–5: commitments
   (`DVEC<32-byte>`, `count <= MAX_AGGREGATION_PROOFS`), `aggregated_blob`
   (RFC-0127 `Blob`, non-empty), `aggregation_system` (`u16` big-endian),
   `aggregated_public_input_root` (32 raw bytes), `proof_count` (`u32`
   big-endian). The encoder calls `verify_structure()` first; the decoder
   validates layout and then `verify_structure()`, wrapping any failure as
   `Err(PceError::MalformedProof(...))`. Add the §7.1.1 test vector (133-byte
   encoding, root `98bedc1b…`).
4. **Total-encoding bound (§7.1.1, §7.3).** In `verify_structure`, replace the
   whole-blob bound with the total-encoding bound: a non-empty
   `aggregated_blob` whose whole canonical encoding
   `66 + 32*proof_count + aggregated_blob.len()` exceeds `MAX_PROOF_BLOB_SIZE`
   returns `PceError::ProofBlobTooLarge { actual: aggregated_blob.len(),
limit: 16_777_150 - 32*proof_count }` (effective limit `16_744_382` at
   `proof_count = 1024`). The decoder path wraps this as `MalformedProof`.
5. **Tests.** Cover the raised bound, the field-5 Blob layout, both codecs'
   refusal cases and round-trips, the taken and refused total-encoding
   boundary, and the §7.1.1 vector.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [ ] `MAX_PROOF_BLOB_SIZE = 16_777_216`, `MAX_PUBLIC_INPUTS = 1024`, and PCE
      field 5 uses the RFC-0127 `Blob` encoding with the 455/487 framing.
- [ ] `IntentProofAttachment` has both canonical codec methods with the §6.3
      bounds and refusal rules; a round-trip vector passes.
- [ ] `AggregatedProof` has both canonical codec methods with the §7.1.1
      layout, the encoder calls `verify_structure`, the decoder wraps failures
      as `MalformedProof`, and the §7.1.1 vector passes.
- [ ] `verify_structure` enforces the total-encoding bound and returns
      `ProofBlobTooLarge` with `limit = 16_777_150 - 32*proof_count`.
- [ ] `cargo fmt -p octo-network` and `cargo clippy --all-targets
  --all-features -- -D warnings` are clean; the new tests pass.

### Type Coverage

| RFC-0859 type / surface                             | Implemented By                             |
| --------------------------------------------------- | ------------------------------------------ |
| `MAX_PROOF_BLOB_SIZE` (16 MiB), `MAX_PUBLIC_INPUTS` | This mission                               |
| `ProofCarryingEnvelope` DCS field 5 Blob            | This mission                               |
| `IntentProofAttachment` canonical codec             | This mission                               |
| `AggregatedProof` canonical codec                   | This mission                               |
| `AggregatedProof::verify_structure` total bound     | This mission                               |
| `IntentProofAttachment::validate_structure`         | `0859b-pce-capabilities-and-proof-routing` |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

No shipped wire shape changed in the RFC amendment; this mission is where the
specified 16 MiB bound and the RFC-0127 Blob field actually change the shipped
codec. `0859d-dom-proof-admission-hook` and `0859b` depend on this mission.
