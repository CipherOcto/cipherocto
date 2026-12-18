---
name: 0984-scope-not-mapped-refusal
description: "RFC-0985 §C10.4 requires a write naming a scope absent from the active scope-to-policy mapping to be refused, but RFC-0984's RetentionSelectionError enumeration allocates no variant for that absence. The implementation added RetentionSelectionError::ScopeNotMapped, which is fail-closed and correct in behaviour but is a type-surface addition to an Accepted RFC's enum. This mission is the RFC-0984 amendment that either allocates the variant or names the existing variant that covers the refusal; it is deferred until that amendment is accepted."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0984
    - RFC-0985
    - mission:0984-the-epoch-retention-policy-seam
---

# Mission `0984-scope-not-mapped-refusal` v1.0

> **DEFERRED — blocked on an RFC-0984 amendment.**
>
> `RetentionSelectionError` is normative surface declared in RFC-0984. Adding a
> variant to it is an RFC change; the implementation added the variant
> fail-closed and documented that RFC-0984 does not allocate it. This mission
> must not be implemented while the RFC is unamended, because the decision
> belongs to the RFC review, not to a mission.

## Status

Deferred (2026-12-17). Owner: the RFC-0984 maintainer. Unblocking condition: an
amendment to RFC-0984 that allocates `ScopeNotMapped` (or states which existing
variant covers an absent scope mapping) is accepted; this mission then moves to
`missions/open/` and aligns the implementation with it.

## RFC

RFC-0984 (Networking): The Epoch Retention Policy Seam — §R4, §R5,
§Error Handling and the `RetentionSelectionError` enumeration; RFC-0985 §C10.4
for the refusal requirement.

## Precedence and dependencies

- **Requires RFC-0984** (Accepted 2026-12-16, v0.3.12) to be amended.
- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) §C10.4, which requires a
  write naming an absent scope to be refused rather than defaulted.
- Depends on `missions/claimed/0984-the-epoch-retention-policy-seam.md` for
  `RetentionSelectionError` and the write boundary that raises the refusal.

## The blocker, measured

| Fact                                                                                                             | Where                                                              | State                                                   |
| ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ------------------------------------------------------- |
| `RetentionSelectionError` variants are declared in RFC-0984                                                      | `rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md` | no variant for an absent `ScopeMapped` scope            |
| `RetentionSelectionError::ScopeNotMapped { scope }`                                                              | `crates/octo-ident/src/retention.rs`                               | present in the implementation; absent from the RFC enum |
| A write under `ScopeMapped` naming a scope absent from `retention_scope_policy` is refused with `ScopeNotMapped` | `crates/octo-ident/src/registry.rs`                                | fail-closed refusal present                             |
| RFC-0985 §C10.4 states an absent scope is refused rather than defaulted                                          | `rfcs/accepted/networking/0985-the-configuration-carrier.md`       | requirement accepted; RFC-0984 has no matching variant  |

## Target

Amend RFC-0984 to close the enum gap, then align the implementation:

- **Allocate the refusal in `RetentionSelectionError`.** Either add
  `ScopeNotMapped { scope }` to the RFC-0984 enumeration with its meaning and
  the reason it is not `InvalidSelection` or `UnknownPolicy`, or state which
  existing variant covers an absent scope mapping and why folding into it is
  not a loss of information.
- **State the enforcement point.** Name that the storage boundary raises the
  refusal under `ScopeMapped` when the document's scope is absent from the active
  `retention_scope_policy` mapping, and that it runs every write.
- **Align the implementation with the accepted surface.** If the RFC allocates
  `ScopeNotMapped`, the Rust enum already matches; if it folds the refusal into
  an existing variant, change the Rust enum and every test that matches
  `ScopeNotMapped`.
- **Sweep the RFC's refusal table.** Add the absent-scope row to RFC-0984's
  §Error Handling table beside the other `RetentionSelectionError` rows, with
  the same yes/no enforcement-point columns.

## Acceptance Criteria

- [ ] RFC-0984's `RetentionSelectionError` enumeration declares the absent-scope
      refusal, either as a `ScopeNotMapped { scope }` variant or by naming the
      existing variant that carries it.
- [ ] RFC-0984's §Error Handling table carries the absent-scope row with its
      enforcement point.
- [ ] The Rust enum in `crates/octo-ident/src/retention.rs` matches the accepted
      RFC enum variant for variant, with no variant the RFC does not declare.
- [ ] A write under `ScopeMapped` naming an absent scope is refused with the
      accepted variant and the document is not stored; a mapped scope writes
      normally.
- [ ] No test or doc comment claims `ScopeNotMapped` is implementation-added
      once the RFC declares it.

## Key Files to Modify

- `rfcs/accepted/networking/0984-the-epoch-retention-policy-seam.md` — the
  `RetentionSelectionError` enumeration and §Error Handling table.
- `crates/octo-ident/src/retention.rs` — `RetentionSelectionError`.
- `crates/octo-ident/src/registry.rs` — the write boundary's absent-scope
  refusal.
- Any test in `crates/octo-ident/` or `crates/octo-ident-storage/` that matches
  `RetentionSelectionError::ScopeNotMapped`.

## Notes

- The current implementation is fail-closed and does not store the document; the
  defect is only that the variant is not in the Accepted RFC's enum.
- RFC-0985 §C10.4 is the source of the refusal requirement; RFC-0984 owns the
  error type that reports it, which is why the amendment belongs to RFC-0984.
