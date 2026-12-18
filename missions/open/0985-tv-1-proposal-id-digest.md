---
name: 0985-tv-1-proposal-id-digest
description: "RFC-0985 §Test Vectors TV-0985-1 fixes the proposal identity inputs, field ids and field order but records its expected digest as outstanding, because a digest computed only by the implementation that defines the encoding verifies nothing. The test in octo-governance-core asserts determinism and field sensitivity without a pinned digest. This mission computes the digest with an independent DCS encoder and pins it."
metadata:
  node_type: mission
  type: implementation
  created: 2026-12-17T00:00:00.000Z
  v: "1.0"
  depends_on:
    - RFC-0985
    - RFC-0126
    - mission:0985-the-configuration-carrier
---

# Mission `0985-tv-1-proposal-id-digest` v1.0

## Status

Open. RFC-0985 §Test Vectors records the TV-0985-1 digest as outstanding and
requires it be pinned against an independent DCS implementation before the
vector is claimed. The inputs, field ids and field order are normative now; the
digest is the missing half.

## RFC

RFC-0985 (Networking): The Configuration Carrier — §C4.1, §C4.1.3 and
§Test Vectors (TV-0985-1).

## Precedence and dependencies

- **Requires RFC-0985** (Accepted 2026-12-16, v0.3.5) §C4.1 and its §Test
  Vectors.
- **Requires RFC-0126** for the DCS field and integer encodings the vector
  names.
- Depends on `missions/claimed/0985-the-configuration-carrier.md` for
  `proposal_id_preimage`, `proposal_id` and the existing TV-0985-1 test.

## What exists, measured

| Fact                                                                              | Where                                         | State                                                            |
| --------------------------------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------------------------- |
| `PROPOSAL_ID_DOMAIN` is the 36-byte `cipherocto/governance-proposal-id/v1`        | `crates/octo-governance-core/src/proposal.rs` | present                                                          |
| `proposal_id_preimage` encodes the ten-field DCS struct with pinned ids and order | `crates/octo-governance-core/src/proposal.rs` | present                                                          |
| `proposal_id` hashes `PROPOSAL_ID_DOMAIN ‖ preimage` with BLAKE3                  | `crates/octo-governance-core/src/proposal.rs` | present                                                          |
| `tv_0985_1_proposal_identity` asserts determinism, field sensitivity and layout   | `crates/octo-governance-core/src/proposal.rs` | present; leaves the expected digest unpinned                     |
| An independent DCS encoder over the §C4.1.3 tables                                | none                                          | absent — the defining implementation is the only one in the tree |
| The pinned expected digest in the vector                                          | none                                          | absent — RFC-0985 records it as outstanding                      |

## Target

- Write an **independent DCS encoder** for the ten-field `ProposalIdentityInput`
  struct directly from RFC-0985 §C4.1.3 and §C4.1.3.1 tables and RFC-0126's
  integer and string rules. It must not call the `octo_determin` DCS helpers
  that `proposal_id_preimage` uses, so a defect in that path cannot agree with
  itself.
- Use the TV-0985-1 fixed inputs exactly: chain id `cipherocto-mainnet`,
  issuer `did:octo:tv0985-1-issuer`, decision `PolicyModification` tag 5,
  payload kind `0x0001` with empty body, governance model `0x0002`, quorum
  `3333`, approval `6667`, voting open `1_700_000_000_000`, voting close
  `1_700_086_400_000`, emergency authority `None` tag 3.
- Compare the independent encoder's preimage byte for byte against
  `proposal_id_preimage`, then compute the digest and pin it as the expected
  value in the test. Any mismatch is a finding to repair before the vector is
  pinned: do not overwrite the expected digest to match a failing implementation.
- Prepare the RFC-0985 §Test Vectors replacement of the outstanding-digest
  sentence with the pinned digest for maintainer review, and record the
  independent encoder's result in the mission notes.

## Acceptance Criteria

- [ ] An independent DCS encoder written from the RFC tables produces the same
      preimage bytes as `proposal_id_preimage` for TV-0985-1.
- [ ] An independent BLAKE3 over `PROPOSAL_ID_DOMAIN ‖ preimage` produces the
      expected digest, recorded as a hex string in the mission notes.
- [ ] The TV-0985-1 test pins the expected digest and fails if any field id,
      field order, tag, length or domain byte changes.
- [ ] The RFC-0985 §Test Vectors update replacing the outstanding digest is
      prepared for the maintainer; the vector is not claimed pinned until that
      text lands.
- [ ] A defect found by the independent encoder is reported and fixed rather
      than absorbed into the expected value.

## Key Files to Modify

- `crates/octo-governance-core/src/proposal.rs` — pin the expected digest in
  the TV-0985-1 test.
- A test-only independent DCS encoder beside the vector test or in
  `crates/octo-governance-core/tests/` — written from RFC-0985 §C4.1.3 rather
  than from `octo_determin`.
- `rfcs/accepted/networking/0985-the-configuration-carrier.md` — the Test
  Vectors text update, for maintainer review.

## Notes

- RFC-0985's rationale for recording the vector as outstanding is the reason
  this mission exists: an implementation that checks its own encoding verifies
  nothing. The independence of the encoder is the acceptance property, not a
  code-style preference.
- The domain length is 36 bytes; an earlier revision of the vector said 35.
