---
name: 0979-the-family-table-scope-question
description: "CLOSED — RFC-0858 v1.113.0 and RFC-0853 v1.7.0 settle the scope of RFC-0858 §4.1's family table as RFC-0858's own labelled derivations, and RFC-0979 v0.22.0 records Q1 as resolved. Under the settled narrow reading the thirteen labels outside the table require no row and RFC-0979's label is admissible. The `ocrypt:nonce:v1` tension is resolved the same way: the prohibition binds ORR only, so octo-network::ocrypt's non-test use is outside it. The re-run census is unchanged: 20 resolved labels passed as the primitive's salt, 13 outside RFC-0858's table and 7 inside it."
metadata:
  node_type: mission
  type: rfc-amendment
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0979
    - RFC-0858
    - RFC-0853
    - RFC-0985
    - mission:0979-operational-key-derivation
---

# Mission `0979-the-family-table-scope-question` v1.0

> **History — the blocker when this mission was filed.**
>
> RFC-0979 Q1 recorded the scope as undecided and blocking, and RFC-0985
> §Future Work said whatever settles it should be scoped by the thirteen-label
> census. Choosing the reading changed normatively whether the thirteen labels
> are admissible and whether RFC-0858 §4.1's table gains rows; the decision
> belonged to the RFC review, not to a mission.

## Status

**Closed 2026-12-18.** The scope question is settled narrow: RFC-0858 v1.113.0
states that §4.1's family table is exhaustive over RFC-0858's own labelled
derivations and is not a tree-wide registry; RFC-0853 v1.7.0 scopes §10's clause
the same way; RFC-0979 v0.22.0 records Q1 as resolved and updates the census and
dependent text. The `ocrypt:nonce:v1` prohibition is scoped to ORR in RFC-0858
§4.1, so `crates/octo-network/src/ocrypt/session.rs`'s non-test use is outside
it and the code's ORR-scoped `FORBIDDEN_DOMAINS` doc comment stays. The census
was re-run after the amendment: **20** resolved labels passed as the primitive's
salt, **13** outside RFC-0858's table and **7** inside it; no row is required for
the thirteen.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §Future Work, "The RFC-0858
family-table scope question"; RFC-0979 (Networking): Operational Key Derivation
From a Root Identity Key — Q1; RFC-0858 §4.1; RFC-0853 §10.

## Precedence and dependencies

- **Requires a decision recorded in an Accepted RFC** — the scope question blocks
  RFC-0979's promotion (RFC-0979 Q1) and RFC-0985 §Future Work records it.
- Depends on `missions/archived/completed/0979-operational-key-derivation.md` for the
  derivation whose label is one of the thirteen.
- RFC-0858 §4.1 and RFC-0853 §10 are the two Accepted texts whose scope
  sentences differ.

## The blocker, measured

| Fact                                                                                                                  | Where                                                   | State                              |
| --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- | ---------------------------------- |
| RFC-0858 §4.1 states the obligation twice: "every derivation in this RFC" and "every derivation that carries a label" | `rfcs/accepted/networking/0858-onion-relay-routing.md`  | two sentences with different scope |
| RFC-0853 §10 states the obligation over the primitive, in a paragraph about `dest_key` inside Onion Relay Extension   | `rfcs/accepted/networking/0853-overlay-cryptography.md` | scope not self-stated              |
| Non-test code passes 20 resolved labels as the primitive's salt; 13 are absent from the table and 7 are present       | RFC-0979 Q1 census                                      | measured; thirteen absent          |
| The primitive                                                                                                         | `crates/cipherocto-hkdf-blake3/src/lib.rs`              | present                            |
| `ocrypt:nonce:v1` is forbidden by one RFC-0858 §4.1 sentence while used as a salt in non-test code                    | `crates/octo-network/src/ocrypt/session.rs`             | tension recorded, not adjudicated  |
| An amendment choosing the reading or adding rows                                                                      | none                                                    | absent — blocked                   |

## Target

Amend the Accepted RFCs to settle the question and apply the answer:

- **Decide the scope.** State whether RFC-0858 §4.1's obligation is scoped to
  RFC-0858's own derivations, global over every labelled derivation, or global
  over the primitive's call sites, and align the two Accepted texts so the
  answer is stated once.
- **Apply the answer to the census.** Under the narrow reading, record that the
  thirteen labels are outside the table and nothing is required. Under either
  broad reading, add the thirteen absent labels from RFC-0979 Q1's census and
  their purposes to the table, or record which ones are refused and must change
  their label.
- **Decide the `ocrypt:nonce:v1` tension.** RFC-0979 Q1 records that one
  RFC-0858 §4.1 sentence forbids it and `crates/octo-network/src/ocrypt/session.rs`
  uses it as a salt in non-test code; the amendment states which sentence
  governs and the consequence for the code.
- **Re-run the census** after the amendment against non-test code and pin it, as
  RFC-0985 §Future Work asks the settling change to be scoped by the census.

## Acceptance Criteria

- [x] The scope reading is recorded in an Accepted RFC and the differing
      sentences in RFC-0858 §4.1 and RFC-0853 §10 agree on it.
- [x] Under the broad reading, the table carries the thirteen labels from
      RFC-0979 Q1's census or records the refusal for each; under the narrow
      reading, the amendment states that the thirteen are outside the table and
      no row is required.
- [x] The `ocrypt:nonce:v1` tension between RFC-0858 §4.1 and
      `crates/octo-network/src/ocrypt/session.rs` is decided and the code or the
      RFC text matches the decision.
- [x] The census is re-run after the amendment and its count is stated in the
      mission's closing record.
- [x] RFC-0979 Q1's blocking status is updated once the decision lands.

## Key Files to Modify

- `rfcs/accepted/networking/0858-onion-relay-routing.md` — §4.1's scope
  sentences and the family table.
- `rfcs/accepted/networking/0853-overlay-cryptography.md` — §10's clause.
- `rfcs/accepted/networking/0979-operational-key-derivation.md` — Q1's status
  and the census table.
- `crates/octo-network/src/ocrypt/session.rs` and
  `crates/octo-network/src/orr/session.rs` — the `ocrypt:nonce:v1` conflict if
  the decision is to change the label.
- `crates/cipherocto-hkdf-blake3/src/lib.rs` — the primitive the census counts
  against.

## Notes

- RFC-0979 Q1's census is the authority for the thirteen labels; this mission
  does not restate the call-site list as a second source.
- RFC-0985's own label is one of the thirteen and is described there as the
  least consequential of them.
- The thirteen absent labels are recorded in RFC-0979 Q1; `octo-sync/src/keyring.rs`
  is one of their call sites.
