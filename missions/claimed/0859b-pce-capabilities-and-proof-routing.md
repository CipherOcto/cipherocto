---
name: 0859b-pce-capabilities-and-proof-routing
description: "Implements the RFC-0859 v2.1.0 verification-pipeline additions that are specified and not shipped. The shipped tree has no ProofSystemCapabilities table or capabilities() lookup, so verify_pce step 3 makes no execution_model or supports_recursion comparison; it has no ProofMetadata derived view; the ProofSubmission intent-type mapping still expects AggregatedProof only instead of any allocated standard ProofType; IntentProofAttachment has no registry-free validate_structure() separated from validate(registry); and MissionProofPolicy has neither required_proof_types nor check_proof_type. This mission adds those surfaces and the §5.2 step 3 and step 4 checks (including MAX_PUBLIC_INPUTS)."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0859
    - RFC-0854
    - 0859c-pce-canonical-codecs-and-bounds
    - pce-pipeline-has-no-verifier-behind-its-refusal
---

# Mission `0859b-pce-capabilities-and-proof-routing` — CLAIMED 2026-12-24

## Status

Claimed (2026-12-24). The RFC-0859 v2.1.0 amendment is specified; nothing here is shipped.

## RFC

RFC-0859 (Networking): Proof-Carrying Envelopes (PCE) — Draft (v2.1.3),
§3.3, §4.2, §5.2 step 3 and step 4, §6.2, §8.1.

## Dependencies

Missions that must be completed before this one:

- `0859c-pce-canonical-codecs-and-bounds` — supplies `MAX_PUBLIC_INPUTS` and
  the canonical codecs this mission's `validate_structure()` and tests read.
- `pce-pipeline-has-no-verifier-behind-its-refusal` — supplies the
  `PceBackend` trait, `PceStatement` and `VerifierEntry.backend` that the
  `verify_pce` step 3 / step 4 work runs alongside.

RFC dependencies: RFC-0859 (Draft), RFC-0854.

## Scope

1. **Capability table (§3.3).** Add `ProofSystemCapabilities` with the exact
   fields `system_id`, `execution_model`, `requires_trusted_setup`,
   `supports_recursion`, `quantum_resistant`, and
   `capabilities(system_id) -> Option<ProofSystemCapabilities>` in the PCE
   module (the shipped `proof_type.rs` or a new `capabilities.rs`). The eight
   rows must match the §3.3 table exactly, and an unallocated id returns
   `None`.
2. **Capability checks (§5.2 step 3).** After the `allowed_proof_systems`
   check in `verify_pce`, require: a `Recursive` PCE's system has
   `supports_recursion = true`; a non-`Recursive` PCE's `execution_model`
   equals `capabilities(system_id).execution_model`; and `require_aggregation`
   requires `Recursive`. Every mismatch is `PceError::PolicyRejected` in the
   §5.2 stated order.
3. **Public-input bound (§5.2 step 4).** Refuse `public_inputs.len() >
MAX_PUBLIC_INPUTS` with
   `PceError::MalformedProof("public_inputs exceed MAX_PUBLIC_INPUTS")` before
   the Merkle root comparison.
4. **`ProofMetadata` (§4.2).** Add the derived view with the five fields
   (`proof_type`, `proof_system`, `execution_model`, `mission_id`,
   `logical_timestamp`) and `ProofMetadata::from_parts(attachment, pce,
expected_intent_id)`, refusing an `attachment.intent_id` mismatch with
   `PceError::IntentMismatch { expected, actual }`. The v2.0.4 fields
   (`generation_timestamp`, `computation_hash`, `dataset_hash`,
   `mission_id: Option`) stay absent.
5. **Proof-type routing (§6.2).** Update
   `validate_proof_type_for_intent`: for intent type `ProofSubmission`
   (`0x0005`), accept any allocated standard `ProofType` in `0x0001..=0x0008`
   and refuse every other value with `PceError::MalformedProof`; every other
   intent type keeps its single expected proof type; `ProofTypeValue::Custom`
   is refused for every intent type. Update the shipped mapping and tests.
6. **`validate_structure()` (§6.2).** Add the registry-free structural check
   on `IntentProofAttachment` running, in order: `proof_blob.len() >
MAX_PROOF_BLOB_SIZE` -> `ProofBlobTooLarge { actual, limit }`; commitment
   mismatch -> `CommitmentMismatch`; empty `proof_blob` ->
   `MalformedProof("empty proof_blob")`; empty `public_inputs` ->
   `MalformedProof("empty public_inputs")`; `public_inputs.len() >
MAX_PUBLIC_INPUTS` -> `MalformedProof("public_inputs exceed
MAX_PUBLIC_INPUTS")`. `validate(registry)` becomes the unregistered
   `proof_type` check (`UnsupportedProofType`) followed by
   `validate_structure()`, preserving the shipped refusal order.
7. **Policy check (§8.1).** Add `required_proof_types: Vec<u16>` to
   `MissionProofPolicy` (empty means any allocated proof type) and
   `check_proof_type(proof_type: u16) -> Result<(), PceError>`: `Ok(())` when
   the list is empty or contains the value, otherwise
   `Err(PceError::PolicyRejected(...))`. It is called by the admission hook
   (§9.1, mission `0859d-dom-proof-admission-hook`), not by `verify_pce`.
8. **Tests.** Cover each capability row, each step 3 refusal, the
   `MAX_PUBLIC_INPUTS` refusal, every `ProofMetadata::from_parts` outcome,
   the §6.2 `ProofSubmission` matrix and `Custom` refusal, the ordered
   `validate_structure` outcomes and `validate` refusal order, and both
   `check_proof_type` outcomes.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [ ] `ProofSystemCapabilities` and `capabilities()` match the eight §3.3 rows
      exactly; an unallocated id returns `None`.
- [ ] `verify_pce` enforces the §5.2 step 3 capability checks in the stated
      order and refuses `public_inputs.len() > MAX_PUBLIC_INPUTS` in step 4.
- [ ] `ProofMetadata` and `from_parts` exist and refuse intent-id mismatch
      with `PceError::IntentMismatch { expected, actual }`.
- [ ] `ProofSubmission` accepts any standard proof type `0x0001..=0x0008`;
      other intent types keep their single expected type; `Custom` is refused.
- [ ] `IntentProofAttachment::validate_structure` exists with the ordered
      checks and `validate(registry)` delegates to it after the registry check.
- [ ] `MissionProofPolicy` carries `required_proof_types` and
      `check_proof_type`; an empty list accepts every proof type.
- [ ] `cargo fmt -p octo-network` and `cargo clippy --all-targets
  --all-features -- -D warnings` are clean; the new tests pass.

### Type Coverage

| RFC-0859 type / surface                                        | Implemented By                                    |
| -------------------------------------------------------------- | ------------------------------------------------- |
| `ProofSystemCapabilities`, table                               | This mission                                      |
| `ProofMetadata`, `from_parts`                                  | This mission                                      |
| `validate_proof_type_for_intent`                               | This mission                                      |
| `IntentProofAttachment::validate_structure`                    | This mission                                      |
| `MissionProofPolicy::required_proof_types`, `check_proof_type` | This mission                                      |
| `MAX_PUBLIC_INPUTS` constant                                   | `0859c-pce-canonical-codecs-and-bounds`           |
| `PceBackend`, `PceStatement`                                   | `pce-pipeline-has-no-verifier-behind-its-refusal` |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

The v2.1.0 changes are specified and not shipped; the shipped tree keeps the
pre-amendment behavior until this mission lands. The `ProofSubmission` intent
mapping change and the registry-free `validate_structure` split are required by
the DOM proof-submission hook (`0859d-dom-proof-admission-hook`).
