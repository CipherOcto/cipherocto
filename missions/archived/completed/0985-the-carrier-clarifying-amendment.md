---
name: 0985-the-carrier-clarifying-amendment
description: "CLOSED — RFC-0985 v0.4.0 settles every input this mission named: §C7.4 allocates the SignedEpochRecord signature preimage and RETENTION_RECORD_SIGNATURE_DOMAIN, §C2.4 pins the CHAIN_PARAMS body as the canonical ChainParams DCS encoding with InvalidPayloadBody { kind } for a malformed body, §C2.5 withdraws ProofChainMismatch (a cross-chain proof is ProofRejected), §C5.5 states the request-scoped applier construction with no authority held by the executor, §C3.1.2 fixes the no-EpochSource boundary epoch at ChainGenesis::genesis_epoch, and Q1 and Q2 are resolved (the document selection is the policy in force while the mission field is a floor-checked declaration; an unregistered payload kind is refused at execution time with UnknownPayloadKind). The implementation now matches the accepted text and no source comment calls a value implementation-pinned."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - RFC-0984
    - mission:0985-the-configuration-carrier
---

# Mission `0985-the-carrier-clarifying-amendment` v1.0

## Status

**Closed 2026-12-18.** RFC-0985 v0.4.0 settles every input this mission named.
The implementation in `crates/octo-ident/src/chain.rs`,
`crates/octo-ident/src/retention_record.rs`,
`crates/octo-ident/src/registry.rs`, `crates/octo-ident/src/chain_config.rs`
and `crates/octo-governance/src/executor.rs` now matches the accepted text:
`ProofChainMismatch` is removed in favour of
`InvalidPayloadBody { kind }` and `ProofRejected`, the record-signature
preimage and `RETENTION_RECORD_SIGNATURE_DOMAIN` cite §C7.4, the no-`EpochSource`
boundary resolves at `ChainGenesis::genesis_epoch` and is pinned by a test, and
no source comment calls a value implementation-pinned.

> **History — the blocker when this mission was filed.**
>
> Each item below was a normative decision RFC-0985 either left unallocated or
> recorded as an open question. The implementation that landed RFC-0985 had to
> choose a fail-closed value so the code could compile and be tested; those
> choices were documented in source as implementation-pinned and were not
> normative. This mission could not be implemented while the RFC was unamended,
> because the decision belonged to the RFC review, not to a mission.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C2, §C5, §C7.4, §C10.2,
§Open Questions Q1 and Q2.

## Precedence and dependencies

- **Requires RFC-0985** to be amended.
- **Requires RFC-0984** where the retention record signature preimage and the
  selection error surface are concerned.
- Depends on `missions/archived/completed/0985-the-configuration-carrier.md` for the
  implementation that pinned each choice, and on
  `missions/archived/completed/0984-the-epoch-retention-policy-seam.md` for
  `RetentionSelectionError` and the write boundary.

## The blocker, measured

| Unresolved input                                                   | Where the RFC leaves it open                                       | What the implementation pins now                                                                                                                                                   |
| ------------------------------------------------------------------ | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SignedEpochRecord::signature` preimage                            | RFC-0985 §C7.4 names no domain, purpose or preimage                | `RETENTION_RECORD_SIGNATURE_DOMAIN` (`cipherocto/retention-record-signature/v1`) in `crates/octo-ident/src/retention_record.rs`, documented as implementation-pinned               |
| `PayloadKind::CHAIN_PARAMS` body encoding                          | RFC-0985 §C2 pins no body encoding for this kind                   | `encode_chain_params_dcs` / `decode_chain_params_dcs` in `crates/octo-ident/src/chain.rs`; a decode failure maps to `ChainConfigError::PayloadNotCovered`                          |
| `ChainConfigError::ProofChainMismatch`                             | RFC-0985 §C2 allocates the variant                                 | unreachable — `IdentityProof` carries only an algorithm and a signature, so the write path maps a context mismatch to `ProofRejected`                                              |
| §C5 `PayloadApplier::apply` and `ProposalExecutor::execute` inputs | RFC-0985 §C5 signatures carry no proof and no retention snapshot   | `ChainParamsApplier` is constructed per request with the caller's `AmendmentAuthorization` and a frozen `EpochRetentionPolicySnapshot` in `crates/octo-governance/src/executor.rs` |
| Boundary epoch when no `EpochSource` is injected                   | RFC-0985 §C10.2 does not state a fallback                          | `RetentionBoundary::current_epoch` resolves at `ChainGenesis::genesis_epoch` in `crates/octo-ident/src/registry.rs`                                                                |
| Q1 — `MissionBounds` interaction with `DocumentNamed`              | RFC-0985 §Open Questions Q1 states the RFC does not say which wins | `MissionParams.retention_policy` narrows against the chain floor as a validation view; the document field and the mission field can name different policies                        |
| Q2 — executor on a proposal whose payload kind is unregistered     | RFC-0985 §Open Questions Q2 states execution-time refusal only     | refusal is `ChainConfigError::UnknownPayloadKind` at execution (`PayloadApplierRegistry::applier`); nothing refuses at proposal time                                               |

## Target

Amend RFC-0985 once to decide each item, then bring the implementation to the
accepted text:

- **Allocate the record signature preimage.** State the domain or purpose bytes
  for `SignedEpochRecord::signature` and have the RFC name them normatively, or
  state that the existing RFC-0983 authorized-write preimage covers the record.
- **Pin the `PayloadKind::CHAIN_PARAMS` body encoding.** Specify the body as the
  canonical `ChainParams` encoding (field order and encoding pinned), and name
  the refusal for a body that does not decode instead of relying on
  `PayloadNotCovered`.
- **Decide `ProofChainMismatch`.** Either specify a proof carrier that carries
  the chain-binding context so the variant is reachable, or withdraw the variant
  from §C2 and state that a mismatched context is `ProofRejected`.
- **Decide the §C5 trait inputs.** Either extend the `PayloadApplier` /
  `ProposalExecutor` signatures to carry the proof and retention snapshot, or
  state that a request-scoped construction is the specified shape and that the
  executor still holds no authority.
- **Decide the no-`EpochSource` boundary epoch.** State whether the boundary
  refuses without an injected epoch source, or resolves at the chain's genesis
  epoch, and state the consequence.
- **Answer Q1 and Q2.** Decide which policy wins under `DocumentNamed` when a
  mission's `retention_policy` and the document's field disagree, and whether an
  unregistered payload kind is refused at proposal time rather than execution.
- **Implement the accepted decisions** as one change, replacing every
  implementation-pinned choice with the RFC's value and updating the source
  comments that call it implementation-pinned.

## Acceptance Criteria

- [x] The RFC-0985 amendment is accepted and names the record signature preimage
      or states the existing authorized-write preimage covers the record.
- [x] The `PayloadKind::CHAIN_PARAMS` body encoding and its refusal for a
      malformed body are pinned in RFC-0985, and `encode_chain_params_dcs` /
      `decode_chain_params_dcs` match the accepted encoding byte for byte.
- [x] `ProofChainMismatch` is either reachable through a specified carrier with a
      test that produces it from a cross-chain context, or removed from §C2 and
      the implementation, with `ProofRejected` covering the mismatch.
- [x] The §C5 trait signatures either carry the proof and snapshot, or the RFC
      states the request-scoped construction is the specified shape; a test
      shows the executor itself holds no authority.
- [x] The boundary's epoch resolution without an `EpochSource` matches the
      accepted rule and a test pins it.
- [x] Q1 and Q2 have recorded decisions and the implementation matches each; no
      test asserts behaviour the accepted text contradicts.
- [x] Every source comment that says a value is implementation-pinned because
      RFC-0985 leaves it unallocated is updated to cite the accepted text.

## Key Files to Modify

- `rfcs/accepted/networking/0985-the-configuration-carrier.md` — the amendment.
- `crates/octo-ident/src/retention_record.rs` —
  `RETENTION_RECORD_SIGNATURE_DOMAIN`, `epoch_record_signature_preimage`,
  `verify_signed_epoch_record`.
- `crates/octo-ident/src/chain.rs` — `encode_chain_params_dcs`,
  `decode_chain_params_dcs` and `ChainConfigError`.
- `crates/octo-ident/src/chain_config.rs` — the params amendment and payload
  coverage rules.
- `crates/octo-ident/src/registry.rs` — `RetentionBoundary::current_epoch`.
- `crates/octo-governance/src/executor.rs` — `PayloadApplier`,
  `ProposalExecutor` and `ChainParamsApplier`.
- `crates/octo-governance-core/src/proposal.rs` — the proposal payload surface if
  Q2 moves refusal to proposal time.

## Notes

- RFC-0985 §C5.3's rule that the executor holds no authority is not in question;
  only the shape of the call that must pass the caller's authority is.
- Each item above was reported in the RFC-0984 / RFC-0985 implementation gaps
  report; this mission is the single carrier for the RFC-0985 side of it.
- `ScopeNotMapped` on the RFC-0984 side is a separate decision and lives in
  `missions/archived/completed/0984-scope-not-mapped-refusal.md`.
