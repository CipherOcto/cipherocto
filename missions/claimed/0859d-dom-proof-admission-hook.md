---
name: 0859d-dom-proof-admission-hook
description: "Implements the RFC-0859 v2.1.0 DOM proof-submission admission hook and the aggregate admission path, which are specified and not shipped. The shipped tree has no check_proof_admission in dom/admission.rs, no DomError::ProofRejected variant, no ProofSubmission payload binding, and no non-test mempool admission caller; check_admission never calls verify_pce. This mission adds the ordered §9.1 hook with its reason codes, the §7.4 aggregate admission checks, and a non-test caller so a ProofSubmission intent is verified before mempool admission."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-24T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0859
    - RFC-0854
    - RFC-0857
    - pce-pipeline-has-no-verifier-behind-its-refusal
    - 0859b-pce-capabilities-and-proof-routing
    - 0859c-pce-canonical-codecs-and-bounds
---

# Mission `0859d-dom-proof-admission-hook` — CLAIMED 2026-12-24

## Status

Claimed (2026-12-24). The RFC-0859 v2.1.0 amendment is specified; nothing here is shipped.

## RFC

RFC-0859 (Networking): Proof-Carrying Envelopes (PCE) — Draft (v2.1.3),
§7.4, §9.1; RFC-0857 (Networking): Deterministic Overlay Mempool (DOM).

## Dependencies

Missions that must be completed before this one:

- `pce-pipeline-has-no-verifier-behind-its-refusal` — supplies the wired
  backend behind `verify_pce`, which step 13 calls.
- `0859b-pce-capabilities-and-proof-routing` — supplies `validate_structure`,
  the `ProofSubmission` proof-type rule and `check_proof_type`.
- `0859c-pce-canonical-codecs-and-bounds` — supplies the attachment and
  aggregate canonical codecs and the `MAX_PUBLIC_INPUTS` bound.

RFC dependencies: RFC-0859 (Draft), RFC-0854, RFC-0857.

## Scope

1. **Hook (§9.1).** Add `check_proof_admission` in
   `crates/octo-network/src/dom/admission.rs` with the §9.1 signature and
   evaluate steps 1–17 in the stated order, returning the first failure:
   intent type `0x0005`; existing `check_admission`; payload root; attachment
   decode; `attachment.intent_id`; proof-type routing; `validate_structure`;
   `policy.check_proof_type`; PCE decode; `ProofCarryingEnvelope::validate`;
   mission match; embedded DOT envelope signature; `verify_pce`; envelope
   replay; aggregate/`Recursive` invariant (and the §7.4 checks with reasons
   `0x0011`, `0x000F`, `0x0010`, `0x0012`, `0x0013`); sender authorization
   check; then `Ok(())`. The caller records the intent in the replay cache and
   inserts it into the mempool only after `Ok(())`.
2. **Error variant (§9.1).** Add `DomError::ProofRejected { intent_id:
[u8; 32], reason: u16 }` in
   `crates/octo-network/src/dom/error.rs`, with the full reason-code table
   (`0x0001`–`0x0013`) defined by the RFC. Keep the existing
   `AdmissionRejected` reason namespace separate.
3. **Aggregate admission (§7.4).** Enforce the §7.4 rules when the
   `ProofSubmission` carries a `Recursive` PCE: proof type `AggregatedProof`
   and `Recursive` iff one another; `verify_pce` returns `Valid`;
   `parent_proof_commitment == Some(PCE_TOP_LEVEL_AGGREGATE_PARENT)`; the
   aggregate decode and `verify_aggregated` defensive checks; no re-run of
   inner proof verification.
4. **Payload binding.** For `ProofSubmission` (`0x0005`), the reassembled DGP
   payload is the canonical `IntentProofAttachment` encoding (§6.3),
   `attachment.proof_blob` is the canonical PCE encoding, and
   `intent.payload_root = BLAKE3-256(payload_bytes)`. No new
   `ProofSubmissionIntent` struct is required; the existing `OverlayIntent`
   carries the intent.
5. **Non-test caller.** Add at least one non-test mempool admission path that
   calls `check_proof_admission` before admitting a `ProofSubmission` intent,
   and add the `envelope_replay_cache` keyed by `pce.envelope.envelope_id`
   per RFC-0850 §11.2. Until this caller exists, `verify_pce` is not part of
   DOM admission and no shipped code may claim it is.
6. **Tests.** Cover every reason code `0x0001`–`0x0013`, the pre-replay
   ordering (envelope id inserted only after `Ok(())`), the mission/network
   refusals, a valid non-aggregate and a valid aggregate admission, and the
   aggregate/`Recursive` invariant in both directions.

## Claimant

@mmacedoeu

## Acceptance Criteria

- [ ] `check_proof_admission` exists with the §9.1 signature and ordered
      steps; the first failure is returned with its reason code.
- [ ] `DomError::ProofRejected { intent_id, reason }` exists and the reason
      table covers `0x0001`–`0x0013`.
- [ ] The §7.4 aggregate admission checks are enforced for `Recursive` PCEs.
- [ ] A non-test admission caller calls `check_proof_admission` for
      `ProofSubmission` intents before mempool insertion.
- [ ] Every reason code and the replay ordering have tests; `cargo fmt -p
  octo-network` and `cargo clippy --all-targets --all-features -- -D
  warnings` are clean.

### Type Coverage

| RFC-0859 type / surface                  | Implemented By                                    |
| ---------------------------------------- | ------------------------------------------------- |
| `check_proof_admission`, reason codes    | This mission                                      |
| `DomError::ProofRejected`                | This mission                                      |
| `ProofSubmission` payload binding        | This mission                                      |
| `IntentProofAttachment` canonical codec  | `0859c-pce-canonical-codecs-and-bounds`           |
| `validate_structure`, `check_proof_type` | `0859b-pce-capabilities-and-proof-routing`        |
| `verify_pce` backend dispatch            | `pce-pipeline-has-no-verifier-behind-its-refusal` |

### Implementation Guide

- `docs/07-developers/networking-implementation-guide.md`

## Notes

`check_proof_admission` calls `verify_pce` (step 13, reason `0x000B` for any
`PceError` and `0x000C` for `Ok(Invalid)`), so it needs the wired backend
mission first. Sender authorization (step 16) is out of band and uses the
caller's existing `DomError::MissionUnauthorized`.
