---
name: 0983-authorized-writes-to-a-did-document
description: "Implements RFC-0983, authorized writes to a DID document. Before this mission the root key was public and satisfied the only check on register, both document-content write methods rewrote rich columns with no proof, no path published a verification method, and check_key_binding did not require a method's derivation purpose to match. This mission adds the root-key proof to the write path at the storage boundary, gives a verification method its provenance producer, and makes the dispatcher's key binding purpose-aware."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0983
    - RFC-0975
    - RFC-0976
    - RFC-0010
    - RFC-0009
---

# Mission `0983-authorized-writes-to-a-did-document` v1.0

## Status

**Closed 2026-12-18 — implemented and verified.** Claimed 2026-12-17 by @mmacedoeu. Created 2026-12-17 from Accepted RFC-0983 v0.8.0. Part of the post-0981
precedence order: RFC-0983 depends on the accepted identity substrate
(RFC-0975, RFC-0976, RFC-0010, RFC-0009), and RFC-0985 and RFC-0984 both require
this mission's write path.

## RFC

RFC-0983 (Networking): Authorized Writes to a DID Document

## Precedence and dependencies

- **Requires RFC-0983** (Accepted 2026-12-15, v0.8.0), RFC-0975, RFC-0976,
  RFC-0010 and RFC-0009.
- **Optional:** RFC-0979 — its derivation output becomes publishable once this
  mission's write path exists. Mission `0979-operational-key-derivation` opens
  that path.
- **Blocks RFC-0985 and RFC-0984** — both require the authorized write.

## What exists, measured

| Fact                                                                                                                       | Where                                                                            | State                                                                                                                                    |
| -------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `request_context` helper                                                                                                   | `crates/octo-ident/src/derived_identity.rs`                                      | present                                                                                                                                  |
| `VerificationMethod.derivation` and `OperationalKeyProvenance`                                                             | `crates/octo-ident/src/rich_document.rs`                                         | present; `VerificationMethod::derived` and `ed25519_derived` populate it; no non-test caller invokes them                                |
| `DocumentWriteAuthorization`, `DOCUMENT_WRITE_DOMAIN`, `document_write_purpose`, `document_body`, `document_write_context` | `crates/octo-ident/src/registry.rs`, `crates/octo-ident/src/derived_identity.rs` | present                                                                                                                                  |
| `DidRegistry::register` and `register_in_chain` signatures                                                                 | `crates/octo-ident/src/registry.rs`                                              | present; both carry `Option<&DocumentWriteAuthorization>`                                                                                |
| `StoolapDidRegistry` write bodies                                                                                          | `crates/octo-ident-storage/src/did_registry.rs`                                  | one shared enforcement body; `register` delegates to `register_in_chain` and `validate_document_write` calls `validate_methods` on write |
| `check_key_binding`                                                                                                        | `crates/octo-protocol/src/dispatch.rs`                                           | present; purpose-aware, with `SignerBinding::WrongPurpose`                                                                               |
| `RegisterRequest` proof                                                                                                    | `crates/octo-identity-resolver-node/src/handlers/registration.rs`                | present; `document_proof` on the register request and on `PublishMethodRequest`                                                          |

## Target

Bring the code to RFC-0983's phases as stated in its §Implementation Phases and
§Specification:

- **Phase 1 — Core:** the `DocumentWriteAuthorization` type, the domain and
  purpose constants, `document_body` and `document_write_context`; the producer
  that populates `VerificationMethod.derivation`; both write signatures take
  `Option<&DocumentWriteAuthorization>`; one shared enforcement body behind both
  write methods (W4.1); the new `DidRegistryError` variants; `validate_methods`
  gains id-uniqueness and root-key duplicate refusal; epoch rules E1, E2 and E3;
  `check_key_binding`'s purpose check and `SignerBinding::WrongPurpose`.
- **Phase 2 — Wiring:** a proof on `RegisterRequest` and a publication request;
  the announce builder's separate `signer_did`; a node crate attaching a
  registry and registering the write purpose at startup.

## Acceptance Criteria

- [x] W1: a document-content write without a valid root-key proof is refused at
      the storage boundary, on both `register` and `register_in_chain`.
- [x] W2: the authorization is not stored in the document.
- [x] W3: a proof made under any other purpose is refused; the write supplies
      `document_write_purpose()` itself.
- [x] W4.1: one enforcement body serves both write methods; a direct storage
      caller cannot bypass the proof.
- [x] W5: method-id uniqueness and root-key duplicate refusal hold on the write
      path.
- [x] W6: a derived method's `(purpose, epoch)` provenance is populated by the
      producer, and a method that is not derived carries none.
- [x] W7: the epoch rules E1, E2 and E3 are enforced at the write boundary.
- [x] `check_key_binding` refuses a key whose purpose does not match with
      `SignerBinding::WrongPurpose`.
- [x] The RFC-0983 §Test Vectors entries are exercised by tests, and the
      workspace lints clean.

## Key Files to Modify

- `crates/octo-ident/src/derived_identity.rs` — `document_write_context` and
  `document_body` beside `request_context`.
- `crates/octo-ident/src/rich_document.rs` — the `derivation` field's producer.
- `crates/octo-ident/src/registry.rs` — both write signatures,
  `DocumentWriteAuthorization`, the new error variants.
- `crates/octo-ident/src/in_memory_did_registry.rs` — the new signatures.
- `crates/octo-ident-storage/src/did_registry.rs` — one enforcement body behind
  both write methods; `register` becomes the delegation.
- `crates/octo-protocol/src/dispatch.rs` — `check_key_binding`'s purpose check.
- `crates/octo-protocol/src/error.rs` — `SignerBinding::WrongPurpose`.
- `crates/octo-identity-resolver-node/src/handlers/registration.rs` — a proof on
  the register request and a publication request.

## Notes

- RFC-0983 §Open Questions Q1 records that the `document_body` byte layout and
  its vector are outstanding. The layout must be pinned by this implementation
  and the vector computed independently; do not implement from an unpinned
  guess.
- The identity-level `DidRegistry::revoke` is a scoped exclusion (Q7), not part
  of this mission.
