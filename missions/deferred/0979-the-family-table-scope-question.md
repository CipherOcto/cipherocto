---
name: 0979-the-family-table-scope-question
description: "RFC-0985 §Future Work records that the scope of RFC-0858 §4.1's family-table obligation is undecided between two Accepted texts and that thirteen labels passed as the primitive's salt by non-test code sit outside the table, of which RFC-0979's is one. Under the narrow reading no amendment is needed; under either broad reading thirteen rows are missing. Settling the scope and applying the answer edits Accepted RFCs and is blocked on a maintainer decision recorded in an accepted amendment."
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

> **DEFERRED — blocked on an accepted RFC amendment deciding the table's scope.**
>
> RFC-0979 Q1 records the scope as undecided and blocking, and RFC-0985
> §Future Work says whatever settles it should be scoped by the thirteen-label
> census. Choosing the reading changes normatively whether the thirteen labels
> are admissible and whether RFC-0858 §4.1's table gains rows; the decision
> belongs to the RFC review, not to a mission.

## Status

Deferred (2026-12-17). Owner: the maintainers of RFC-0858, RFC-0853 and RFC-0979.
Unblocking condition: an accepted amendment deciding the scope reading and, if
the broad reading wins, adding the table rows; this mission then moves to
`missions/open/` and implements the accepted rule.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §Future Work, "The RFC-0858
family-table scope question"; RFC-0979 (Networking): Operational Key Derivation
From a Root Identity Key — Q1; RFC-0858 §4.1; RFC-0853 §10.

## Precedence and dependencies

- **Requires a decision recorded in an Accepted RFC** — the scope question blocks
  RFC-0979's promotion (RFC-0979 Q1) and RFC-0985 §Future Work records it.
- Depends on `missions/claimed/0979-operational-key-derivation.md` for the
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

- [ ] The scope reading is recorded in an Accepted RFC and the differing
      sentences in RFC-0858 §4.1 and RFC-0853 §10 agree on it.
- [ ] Under the broad reading, the table carries the thirteen labels from
      RFC-0979 Q1's census or records the refusal for each; under the narrow
      reading, the amendment states that the thirteen are outside the table and
      no row is required.
- [ ] The `ocrypt:nonce:v1` tension between RFC-0858 §4.1 and
      `crates/octo-network/src/ocrypt/session.rs` is decided and the code or the
      RFC text matches the decision.
- [ ] The census is re-run after the amendment and its count is stated in the
      mission's closing record.
- [ ] RFC-0979 Q1's blocking status is updated once the decision lands.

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
