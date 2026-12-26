---
title: "RFC-0854p-a: Verification Key Lifecycle — Merkle Commitment, Rotation and Revocation"
status: Accepted
version: 0.4.0
created: 2026-12-24
updated: 2026-12-26
authors:
  - CipherOcto Core Team
related:
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0859 (Networking): Proof-Carrying Envelopes
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0852 (Networking): Deterministic Gossip Protocol
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0127 (Numeric): DCS Blob Amendment
---

# RFC-0854p-a: Verification Key Lifecycle — Merkle Commitment, Rotation and Revocation

## Status

Accepted (2026-12-25) — v0.4.0 amendment (2026-12-26): RFC-0854p-b acceptance edits (§11) applied

Promoted from Draft after four adversarial review rounds and a follow-up
verification lens returned PASS with no CRITICAL, HIGH or MEDIUM substantive
finding. The acceptance edit applies the §13 supersession to RFC-0854 §7/§8, aligns
RFC-0854 §Test Vectors with RFC-0859 §2.2's `MAX_PROOF_BLOB_SIZE = 16_777_216`,
and records `VkManifest = 0x0009` in RFC-0852 §3; no other normative rule
changed. The patch-family identifier (`0854p-a`) is retained rather than
renumbered into a standalone 0800–0899 number.

The v0.4.0 amendment (2026-12-26) applies the RFC-0854p-b §11 acceptance-edit
rows about RFC-0854p-a: format `0x0002` (multi-key threshold) support, the
`ProvisionedVkAuthority` provisioning path, extended `VkError` variants, STWO
structural validation at admission, the `VkManifestFetch = 0x000A` chain fetch
by pointer, and the reserved DGP range `0x000B-0xFFFF`.

The codec, VK signing and resolution, registry integration and DGP carrier are
implemented in `crates/octo-network/src/dot/pce/vk.rs`,
`crates/octo-network/src/dot/pce/registry.rs` and
`crates/octo-network/src/dgp/object.rs` by missions 0854p-a1, 0854p-a2 and
0854p-a3. `verify_pce` itself does not enforce the VK lifecycle; resolution
builds the `VerifierRegistry` entries it reads.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

RFC-0854 §8 states that verification-key generation, distribution, rotation and
revocation exist only as planned work; RFC-0859 §5.6.1 fixes the STWO
verification-key encoding and leaves its distribution to this amendment. This
RFC specifies the missing surface: a canonically encoded, signed
**verification-key manifest** (`VkManifest`) whose records are committed under a
domain-separated RFC 6962 Merkle root (`vk_root`), deterministic epoch-bounded
**rotation** with no overlapping active keys, signed **revocation** that follows
RFC-0853 §12's non-retroactive rule, and the resolution procedure that turns a
manifest into the `VerifierRegistry` entries `verify_pce` reads.

## Dependencies

**Requires:**

- RFC-0854 (Networking): Deterministic Proof Substrate — §8 VK management, §7 registry
- RFC-0859 (Networking): Proof-Carrying Envelopes — §5.6 backend boundary, §5.6.1 STWO VK encoding, §10 registry
- RFC-0853 (Networking): Overlay Cryptography — §1.1 HKDF-BLAKE3, §12 key rotation and revocation
- RFC-0126 (Numeric): Deterministic Serialization — DCS struct and `Option` encoding
- RFC-0127 (Numeric): DCS Blob Amendment — `Blob` field encoding

**Optional:**

- RFC-0852 (Networking): Deterministic Gossip Protocol — manifest gossip object (§8)
- RFC-0851 (Networking): Gateway Discovery Protocol — GDP capability bitmask ownership (§13)

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles)
> 2. All "Requires" RFCs MUST be listed as mission prerequisites
> 3. Optional dependencies MUST be documented separately from required
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted

## Design Goals

| Goal | Target                                                                                                                                                                                                                                                                          | Metric                                                          |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| G1   | Any two decoders of the same manifest bytes agree on `vk_root` and every record                                                                                                                                                                                                 | Bit-identical 32-byte root across implementations               |
| G2   | At any `current_epoch`, at most one active VK record exists per `proof_system_id`                                                                                                                                                                                               | Zero overlapping `[valid_from_epoch, valid_until_epoch)` ranges |
| G3   | A manifest is accepted only with a signature by the creator-provisioned VK signing authority (`ProvisionedVkAuthority`): a single-key authority's key is derived from `mission_root_key`, while a multi-key authority's keys are independently generated and creator-authorized | Signature check precedes registry construction                  |
| G4   | Revocation is effective from `revoked_at_epoch` and never retroactive                                                                                                                                                                                                           | Proofs made before the revocation epoch keep their validity     |
| G5   | A manifest names its predecessor and higher epoch so a superseded manifest cannot be replayed                                                                                                                                                                                   | `previous_vk_root` chain and `epoch` check                      |

## Motivation

RFC-0854 §7's `VerifierRegistry` sketch is a suite-keyed map, and RFC-0859 §10's
shipped registry is an in-process map keyed by `proof_system_id`; neither carries
a commitment to its keys. A node that receives a registry entry by any channel
cannot prove to a peer which keys it holds, cannot prove that one key is a member
of a particular key set, and has no deterministic rule for which key verifies a
proof across a key change. RFC-0854 §8's planned "dual-verification period with
a configurable transition window" is a schedule for a fleet that does not exist,
and BLUEPRINT §Compatibility forbids such windows in a pre-production tree.

This RFC replaces that sketch with a key lifecycle that is a function of the
signed manifest and a shared `current_epoch` alone:

1. a record format whose STWO encoding is RFC-0859 §5.6.1's,
2. a manifest committed by a domain-separated Merkle root,
3. non-overlapping epoch validity so rotation has no dual-verification window,
4. signed revocation with the non-retroactive rule of RFC-0853 §12,
5. a deterministic resolution into `VerifierRegistry` entries.

## Roles and Authorities

### Role/Authority Coverage Table

| Role                   | Identifier                                                                 | Authority Scope                                          | Lifecycle                                                                                                                                                                      | Source/Ref                        |
| ---------------------- | -------------------------------------------------------------------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------- |
| VK signing key         | `vk_signing_seed` + public key (single-key) or authorized keys (multi-key) | sign a `VkManifest` for its mission                      | single-key key derived from `mission_root_key`; multi-key keys independently generated and creator-authorized; provisioned to verifiers as a creator-signed `VkSigningContext` | §5, RFC-0853 §1.1, RFC-0854p-b §2 |
| Manifest publisher     | holder of the authorized VK signing key(s)                                 | publish `VkManifest` bytes to peers                      | stateless (each manifest is self-authenticating; epoch-ordered `previous_vk_root` chain); a multi-key manifest is published by holders of at least `threshold` authorized keys | §3, §8                            |
| Gossip relay           | DGP gateway (RFC-0852)                                                     | forward `VkManifest` object bytes                        | none; MAY forward without verifying                                                                                                                                            | §8 (RFC-0852 §3)                  |
| Proof-system registrar | `VerifierRegistry` entry                                                   | replace a system's verification key at an epoch boundary | epoch-bounded; one active record per system                                                                                                                                    | §6, §8, RFC-0859 §10              |
| Mission policy owner   | `MissionProofPolicy`                                                       | choose which `proof_system_id` values a mission requires | managed by RFC-0855 mission state                                                                                                                                              | RFC-0859 §8.1                     |

### Authorities

1. **Manifest signing** — a manifest is accepted when its signature verifies
   under the `ProvisionedVkAuthority` derived from the creator-signed
   `VkSigningContext` (RFC-0854p-b §2) (§8 step 3). A single-key authority's
   key is `vk_signing_public_key = Ed25519_public_key(vk_signing_seed)` derived
   from `mission_root_key` (§5), as before; a multi-key authority's keys are
   independently generated and creator-authorized, so a compromised
   `mission_root_key` does not grant multi-key signing authority. A single-key
   manifest is published by the holder of the matching private key (a holder of
   `mission_root_key` can derive it), and a multi-key manifest is published by
   holders of at least `threshold` authorized keys. The resolver checks the
   signature against the provisioned authority, not the key's provenance;
   misprovisioning is listed in the Implicit Assumptions Audit. A compromised
   single-key `mission_root_key` is total authority for that single-key
   authority (§Security Considerations).
2. **Rotation and revocation** — expressed only by publishing a manifest whose
   record for a system changes its epoch bounds or `status`; no separate
   revocation message, CRL or per-key admin call is defined by this RFC.
3. **Registry construction** — a verifying node builds `VerifierRegistry`
   entries solely from a manifest that passed §8; it MUST NOT mix records from
   two manifests or accept a record supplied out of band.
4. **Policy selection** — `MissionProofPolicy` (RFC-0859 §8.1) decides which
   systems are acceptable for a mission; this RFC does not override it.

### Role transitions

A VK record has a deterministic lifecycle (§9): `Active` → `Expired` (its
`valid_until_epoch` passes) or `Active` → `Revoked` (a newer manifest marks
`status = Revoked` with `revoked_at_epoch`). Both transitions are evaluated from
the signed record and the shared `current_epoch`; neither requires a stateful
actor. A manifest has no lifecycle beyond being current or superseded by a
manifest with a strictly higher `epoch` chained through `previous_vk_root`
(§6, §8).

### Out-of-scope roles

- **Trusted-setup ceremony participants** — for SNARK/PLONK systems the setup
  ceremony is outside this RFC; the ceremony's output bytes are the
  `verification_key` field of a record and their validation is the proof
  system's business.
- **GDP capability bit advertisement** — RFC-0851 §5 owns the GDP capability
  bitmask; this RFC withdraws RFC-0854 §7's conflicting bit assignment (§13) and
  does not add a per-system capability bit.
- **DGP payload-kind allocation** — RFC-0852 §3 records
  `GossipObjectType::VkManifest = 0x0009` at acceptance and narrows the reserved
  range to `0x000B-0xFFFF` after recording `VkManifestFetch = 0x000A`
  (RFC-0854p-b §3); §8 names the value (§13).

## Specification

### 1. Scope and Relationship to the RFC-0854 Patch Family

This amendment specifies only the verification-key lifecycle. `ProofSuiteId`,
`ProofSystemId`, the proof-carrying envelope, aggregation and the witness model
remain owned by RFC-0854 and RFC-0859. Where this RFC and an Accepted RFC differ,
the difference is recorded in §13; the acceptance edit applied those
replacements to RFC-0854 and RFC-0852.

Within this document, "record bytes" always means the canonical DCS encoding of
`VkRecord` (§2) and "manifest bytes" means the canonical DCS encoding of
`VkManifest` (§3). All multi-byte integers are big-endian, all DCS struct fields
are prefixed by their `u32` field id, and an `Option<T>` is the tag byte `0x00`
for `None` or `0x01` followed by the value for `Some` (RFC-0126 §Composite Serialization).

### 2. Verification-Key Record (`VkRecord`)

```rust
/// A single verification-key record (RFC-0854p-a §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkRecord {
    /// Proof system this key verifies (RFC-0859 §3.1)
    pub proof_system_id: u16,
    /// Per-manifest key version; non-zero and unique per proof_system_id
    pub vk_version: u32,
    /// Opaque per-system key bytes; STWO uses RFC-0859 §5.6.1
    pub verification_key: Vec<u8>,
    /// 0x00 = Active, 0x01 = Revoked
    pub status: u8,
    /// First epoch at which this record is active (inclusive)
    pub valid_from_epoch: u64,
    /// First epoch at which this record is no longer active (exclusive), or None
    pub valid_until_epoch: Option<u64>,
    /// First epoch at which revocations take effect; Some iff status = 0x01
    pub revoked_at_epoch: Option<u64>,
}
```

`VkRecord` is a DCS struct with field ids 1–7 in declared order:

| Field ID | Field               | Encoding                                                                                                             |
| -------- | ------------------- | -------------------------------------------------------------------------------------------------------------------- |
| 1        | `proof_system_id`   | `u16` big-endian; MUST be an allocated `ProofSystemId` (in this revision `0x0001–0x0008`), else `UnknownProofSystem` |
| 2        | `vk_version`        | `u32` big-endian; MUST be non-zero                                                                                   |
| 3        | `verification_key`  | RFC-0127 DCS `Blob`: `[u32_be length][bytes]`; `1 <= length <= MAX_VERIFICATION_KEY_SIZE`                            |
| 4        | `status`            | `u8`: `0x00` Active, `0x01` Revoked; any other value is `Malformed`                                                  |
| 5        | `valid_from_epoch`  | `u64` big-endian                                                                                                     |
| 6        | `valid_until_epoch` | DCS `Option<u64>`: `0x00` for `None`, or `0x01` then `u64` big-endian                                                |
| 7        | `revoked_at_epoch`  | DCS `Option<u64>`: `0x00` for `None`, or `0x01` then `u64` big-endian                                                |

Bounds (normative constants of this RFC):

```rust
pub const MAX_VERIFICATION_KEY_SIZE: usize = 262_144; // 256 KiB
pub const MAX_VK_RECORDS: usize = 64;
```

- A record with `valid_until_epoch = Some(t)` MUST have `t > valid_from_epoch`,
  else `InvalidValidityRange`.
- `status = 0x00` MUST have `revoked_at_epoch = None`; `status = 0x01` MUST have
  `revoked_at_epoch = Some(t)`. A mismatch is `Malformed`.
- `vk_version` is a per-manifest identifier unique within one `proof_system_id`.
  It is not required to exceed a version used by an earlier manifest; ordering
  between key sets is the manifest chain of §6 and §8, not `vk_version`.
- A decoder that meets a field id outside 1–7, an out-of-order field id,
  trailing bytes, a zero `vk_version`, a zero-length `verification_key`, or a
  length above `MAX_VERIFICATION_KEY_SIZE` fails without allocating past the
  declared length.
- **Shipped status.** `VkRecord` and its validation are implemented in
  `crates/octo-network/src/dot/pce/vk.rs`; the `VerifierEntry` in
  `dot/pce/registry.rs` carries `proof_system`, `verification_key`,
  `registered_at`, `expires_at` and the RFC-0859 §5.6 `backend`, and
  `resolve_vk_manifest` builds entries from Active records.

### 3. Verification-Key Manifest (`VkManifest`)

```rust
/// A signed set of verification-key records (RFC-0854p-a §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkManifest {
    /// Manifest format version: `0x0001` single-key, `0x0002` multi-key threshold
    pub version: u16,
    /// Network the manifest is valid for
    pub network_id: u32,
    /// Mission whose keys this manifest binds
    pub mission_id: [u8; 32],
    /// Logical epoch at which the manifest was published
    pub epoch: u64,
    /// Records sorted by (proof_system_id, vk_version) ascending
    pub records: Vec<VkRecord>,
    /// Merkle root over the canonical record bytes (§4)
    pub vk_root: [u8; 32],
    /// vk_root of the manifest this one supersedes; None for the first
    pub previous_vk_root: Option<[u8; 32]>,
    /// Format `0x0001`: Ed25519 signature by the mission VK signing key (§5);
    /// format `0x0002`: fixed-slot signature list `DVEC<Option<[u8; 64]>>` with
    /// one slot per authorized key (RFC-0854p-b §5)
    pub signature: [u8; 64],
}
```

`VkManifest` is a DCS struct with field ids 1–8 in declared order:

| Field ID | Field                                                          | Encoding                                                                                                                                                                              |
| -------- | -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1        | `version`                                                      | `u16` big-endian; `0x0001` (single-key authority) or `0x0002` (multi-key threshold authority, RFC-0854p-b §5) selected by authority kind; other values are `Malformed`                |
| 2        | `network_id`                                                   | `u32` big-endian                                                                                                                                                                      |
| 3        | `mission_id`                                                   | 32 raw bytes                                                                                                                                                                          |
| 4        | `epoch`                                                        | `u64` big-endian                                                                                                                                                                      |
| 5        | `records`                                                      | `DVEC<VkRecord>`: `u32_be(count)` then each record's canonical DCS bytes in order, `1 <= count <= MAX_VK_RECORDS`                                                                     |
| 6        | `vk_root`                                                      | 32 raw bytes                                                                                                                                                                          |
| 7        | `previous_vk_root`                                             | DCS `Option<[u8; 32]>`: `0x00` for `None`, or `0x01` then 32 bytes                                                                                                                    |
| 8        | `signature` (format `0x0001`) / `signatures` (format `0x0002`) | Format `0x0001`: 64 raw bytes; format `0x0002`: `DVEC<Option<[u8; 64]>>` — `u32_be(count)` then one slot per authorized key, each `0x00` absent or `0x01` + 64 bytes (RFC-0854p-b §5) |

- **Canonical record order.** Records MUST be sorted by `(proof_system_id,
vk_version)` ascending. Duplicate `(proof_system_id, vk_version)` pairs are
  refused with `DuplicateRecord`; an unsorted list is refused with `Malformed`
  rather than re-sorted silently.
- **Format version and ordering.** `version` is the manifest format version —
  `0x0001` is the single-key format and `0x0002` is the multi-key threshold
  format, selected by the provisioned authority kind (RFC-0854p-b §5); it is not
  a sequence number. Successive manifests are ordered by the `previous_vk_root`
  chain and a strictly increasing `epoch` (§6, §8).
- **Maximum length.** A record is at most `65 + MAX_VERIFICATION_KEY_SIZE =
262_209` bytes. For format `0x0001`, the fixed manifest overhead is 179 bytes
  when `previous_vk_root = None` and 211 bytes when it is `Some` (field ids and
  lengths included), so the maximum format-`0x0001` manifest length is
  `211 + 64 * 262_209 = 16_781_587` bytes (achieved with `Some`). For format
  `0x0002`, fields 1–7 fixed overhead is 111 bytes with `previous_vk_root = None`
  and 143 bytes with `Some`, and field 8 adds at most `4 + 4 + 65n` bytes
  (1048 at `n = 16`), so the format-`0x0002` total fixed overhead with `Some` at
  `n = 16` is `143 + 1048 = 1191` bytes and the maximum format-`0x0002` manifest
  length is `16_782_567` bytes; the DGP `VkManifest = 0x0009` payload bound is
  `16_782_567` bytes over both versions. A decoder MUST refuse an input longer
  than its format's bound before allocating (format `0x0001` above `16_781_587`,
  format `0x0002` above `16_782_567`), and a `records` count above
  `MAX_VK_RECORDS` is refused with `TooManyRecords`.
- The manifest's `network_id` and `mission_id` bind it to one mission; the
  resolution caller compares them to its own mission context (§8 steps 2–3).

### 4. Merkle Commitment and Inclusion Proof (`VkCommitment`)

`vk_root` commits to the manifest's `records` in their canonical order with the
RFC 6962 Merkle Tree Hash split rule and a single domain tag, mirroring RFC-0859
§2.1:

- `leaf_hash(record_bytes) = BLAKE3(0x00 || "cipherocto/vk/leaf/v1" || record_bytes)`;
- `internal(left, right) = BLAKE3(0x01 || left || right)`;
- for `n > 1` leaves, split at `k` = the largest power of two strictly less than
  `n`: `MTH = internal(MTH(leaves[..k]), MTH(leaves[k..]))`;
- an odd trailing leaf is a subtree of its own and is NEVER duplicated;
- an empty leaf list yields 32 zero bytes; a manifest requires at least one
  record, so a manifest `vk_root` is never zero.

The rule does not reuse RFC-0851 §4's untagged, odd-duplicating Merkle algorithm:
adding a key record must not change any existing leaf or root, and duplicating a
trailing leaf makes `[a, b]` and `[a, b, b]` share a root.

An **inclusion proof** for record index `i` (`0 <= i < records.len()`) is:

```rust
/// Merkle inclusion proof for one VkRecord (RFC-0854p-a §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkInclusionProof {
    /// Index of the record in the manifest's canonical order
    pub record_index: u32,
    /// Sibling hashes from the leaf's parent up to the root; at most 32
    pub siblings: Vec<[u8; 32]>,
}
```

Verification algorithm (normative, deterministic):

```text
1. Refuse if record_index >= record_count, or siblings.len() > 32; return Malformed
2. Let n = record_count, i = record_index, lo = 0, hi = n, acc = leaf_hash(record_bytes_i).
   Compute the descent path top-down and record one direction per level:
   directions = []
   While hi - lo > 1:
     k = largest power of two strictly less than (hi - lo)
     If i < lo + k: directions.push(Left);  hi = lo + k
     Else:          directions.push(Right); lo = lo + k
3. Require siblings.len() == directions.len(); otherwise Malformed
4. Let d = directions.len(). For j = 0 .. d-1 (bottom-up from the leaf's parent):
   dir = directions[d - 1 - j]
   If dir == Left:  acc = internal(acc, siblings[j])
   Else:            acc = internal(siblings[j], acc)
5. Check acc == vk_root; mismatch is CommitmentMismatch
```

Step 2 records the same root-to-leaf split decisions the tree builder makes, so
`directions` is determined by `(record_index, record_count)` and the bottom-up
sibling list is folded back in the reverse order of the descent (parent level
first). Step 3 rejects a missing or extra sibling instead of accepting a
tautology. The proof is only as good as
the manifest signature (§5): a verifier MUST verify the manifest before trusting
`vk_root`.

- **Test vector.** With the two records of the §Test Vectors manifest,
  `leaf_hash` values are `c217150d62fbbdbfd3288ac52c7e3982a8999e062bf818580c13e063a095d1a5`
  (record 1) and `e6ad4d3dac2daf6bcffed9a943e60dbf03b2707c436b9f58705aa0d845be1f2e`
  (record 2), and `vk_root` is
  `5fa7b99c0e81096ed19d414f778591219770350c3d18bd888b6c406e09fe199e`.
  The inclusion proof for record 2 is `record_index = 1` with
  `siblings = ["c217150d62fbbdbfd3288ac52c7e3982a8999e062bf818580c13e063a095d1a5"]`,
  which reconstructs `internal(leaf1, leaf2) = vk_root`.
- **Algorithm check vector (`n = 3`, non-leftmost path).** Add a third record
  `proof_system_id = 0x0003`, `vk_version = 2`,
  `verification_key = [0x01]`, `status = 0x00`, `valid_from_epoch = 0`,
  `valid_until_epoch = None`, `revoked_at_epoch = None`, whose canonical bytes
  are 50 bytes,
  `0000000100030000000200000002000000030000000101000000040000000005000000000000000000000006000000000700`,
  with `leaf_hash = 408345fb8001ed83521bfc0eae4ed9da45881f4259bf9afad24cfa7773def98a`.
  With leaves `[leaf1, leaf2, leaf3]` the tree is
  `internal(internal(leaf1, leaf2), leaf3)` and the root is
  `19ba337aa749000c45d655bfaec609ea09c92ab3e6a0cd12a16665a193855a98`. The inclusion
  proof for index 1 (leaf2) has `siblings = [leaf1, leaf3]` (leaf's parent
  first, then root level); step 2 records `directions = [Left, Right]`, and step
  4 computes `internal(leaf1, leaf2)` then `internal(internal(leaf1, leaf2),
leaf3)`.

### 5. VK Signing Key and Manifest Signature

For a single-key authority (format `0x0001`), the VK signing key is derived from
the mission root key per RFC-0853 §1.1's HKDF-BLAKE3 (BLAKE3
extract-and-expand, **not** RFC 5869):

```text
vk_signing_seed       = HKDF-BLAKE3(salt = "cipherocto/dps/vk/sign/v1",
                                    ikm  = mission_root_key,
                                    info = mission_id,
                                    length = 32)
vk_signing_public_key = Ed25519_public_key(vk_signing_seed)
```

A multi-key authority (format `0x0002`) signs with independently generated
creator-authorized keys per RFC-0854p-b §2 and §5; those keys are not derived
from `mission_root_key`.

The parameter order and semantics are RFC-0853 §1.1's named-argument order
`(salt, ikm, info, length)`: the `salt` context string is the value truncated
to 32 bytes by that RFC's extract step, `info` is used exactly as given in
expand (here `mission_id`, already 32 bytes), and the output is taken from the
concatenated expand blocks. This supersedes RFC-0854 §8's positional
`HKDF-BLAKE3(mission_root_key, "dps:vk:sign:v1", mission_id, 32)` sketch, whose
first positional argument would read as `salt` under RFC-0853 §1.1's order;
with the named arguments above, `mission_root_key` is `ikm` and the domain tag
is `salt`. The third positional argument `mission_id` remains `info`.

**Signing preimage** (domain-separated, signature excluded). For format `0x0001`
(single-key authority) the preimage is:

```text
"cipherocto/vk/manifest/v1" ||
dcs_struct(manifest fields 1 through 7, in order)
```

Format `0x0002` (multi-key authority) signs
`VK_MANIFEST_V2_SIGNING_DOMAIN || dcs_struct(fields 1 through 7)` per
RFC-0854p-b §5.

Field 8 is not part of the preimage. For format `0x0001` (single-key authority),
the one signature is an Ed25519 signature over the preimage bytes produced with
`vk_signing_seed` and verified with `vk_signing_public_key`. For format `0x0002`
(multi-key authority), each present slot is an Ed25519 signature over the
RFC-0854p-b §5 fields-1–7 preimage verified against `authority.signing_keys[i]`,
with at least `threshold` valid slots (RFC-0854p-b §5, §8 step 3). A verifier
receives the provisioned authority as a creator-signed `VkSigningContext`
(`ProvisionedVkAuthority`, RFC-0854p-b §2) rather than a single out-of-band
`vk_signing_public_key`; the single-key authority is the exact generalization of
that input. Verification failure is `InvalidSignature`.

- **Test vector.** With the §Test Vectors manifest, the 222-byte unsigned
  manifest (fields 1–7) hashes to
  `6da6c65f970207ee6d45521717486da69a879ced78f4bafc5269b0acec7543b5`; the
  247-byte signing preimage (25-byte tag + 222 bytes) hashes to
  `04a78c8bb28e403c7650583530b64f4291cd22eb706ce188a9259b32aa5c2c03`.
  Signing those bytes yields the 64-byte signature; the signed 290-byte manifest
  with a placeholder `[0x99; 64]` signature hashes to
  `da0dccb1d1d420fb35dd6cf1304f9558cfe7db2702b7a66771fc60ee5be0d634` (the
  placeholder value is illustrative; the signature bytes are key-dependent).

- **Shipped status.** `vk_signing_seed`, `vk_signing_public_key`, the signing
  preimage and signature verification are implemented in
  `crates/octo-network/src/dot/pce/vk.rs`; for a single-key authority (format
  `0x0001`) the seed is derived only by the manifest signer from the provisioned
  mission root key, while a multi-key authority (format `0x0002`) signs with
  independently generated creator-authorized keys per RFC-0854p-b §2 and §5.

### 6. Rotation

Rotation is deterministic and window-free: a key change is a manifest whose
records for one `proof_system_id` partition the epoch line.

- **Non-overlap invariant.** For any two records in one manifest with the same
  `proof_system_id`, their validity intervals `[valid_from_epoch,
valid_until_epoch)` (with `None` = unbounded) MUST be disjoint. Any overlap,
  including a second record for a system whose existing record has
  `valid_until_epoch = None`, is `EntryOverlap`. With disjoint intervals, at any
  `current_epoch` at most one record per system is active (G2).
- **Canonical rotation.** A manifest may carry the outgoing record with
  `valid_until_epoch = Some(E)` and the incoming record with
  `valid_from_epoch = E` and a higher `vk_version`. At epochs `< E` the outgoing
  record is active; at epochs `>= E` only the incoming record is active.
- **No dual-verification period.** Because intervals cannot overlap, a verifier
  never accepts a proof under two keys at one epoch, and there is no configurable
  transition window. RFC-0854 §8's planned "dual-verification period" is
  withdrawn (§13); a proof MUST verify under the single record active at
  `current_epoch`.
- **Epoch source.** `current_epoch` is the same shared admission epoch that
  RFC-0859 §5.4 makes a consensus input; verification nodes MUST use one
  `current_epoch` for an admission decision, so the active record is a consensus
  input, not a local clock reading.
- **Manifest chaining.** A successor manifest MUST have a strictly greater
  `epoch` than its predecessor (`NonMonotonicEpoch` otherwise) and its
  `previous_vk_root` MUST equal the predecessor's `vk_root`
  (`PreviousRootMismatch` otherwise). The first manifest for a mission carries
  `previous_vk_root = None` and is accepted only when the node holds no
  accepted manifest. The manifest format `version` is `0x0001` for the
  single-key authority and `0x0002` for the multi-key threshold authority,
  selected by the provisioned authority kind (RFC-0854p-b §5), and is not a
  sequence number. Together the predecessor root and the strictly
  increasing epoch prevent replaying a superseded manifest (including a chain
  that revisits an earlier key set) and prevent a first manifest from claiming a
  predecessor the node never accepted; a caller-supplied `last_accepted`
  record carries both values (§8 step 7).
- **Key versions are per manifest.** `vk_version` MUST be non-zero and unique
  within a manifest for one `proof_system_id` (`DuplicateRecord` otherwise).
  A successor manifest MAY reuse a `vk_version` for a record that persists
  across manifests (for example, the same record flipping `status` to Revoked),
  and no cross-manifest version ordering is required or checked because the
  manifest chain orders key sets.

### 7. Revocation

Revocation is a signed record status, not a separate message:

- A revocation manifest marks the affected record `status = 0x01` with
  `revoked_at_epoch = Some(t)`. Because the record remains in the manifest, its
  `vk_root` changes and the manifest must be signed by the mission VK signing
  key.
- **Effectiveness.** At `current_epoch >= t` the record is unusable: it has
  state `Revoked` (§9) and is omitted from the built registry without failing
  resolution of the other records in the manifest. At `current_epoch < t` the
  record is still usable if its validity interval covers the epoch, preserving
  RFC-0853 §12's non-retroactive rule: a proof accepted before the revocation
  epoch is not re-judged. Revocation applies to any later proof submitted under
  that record.
- **Range interaction.** A revoked record's `valid_until_epoch`, when present,
  is at most `Some(t)`; a record with `valid_until_epoch` later than
  `revoked_at_epoch` is refused as `Malformed`.
- **No active record.** If revocation or expiry leaves a `proof_system_id`
  with no active record, the manifest simply has no entry for it; whether that
  system is then refused is decided by `MissionProofPolicy` and `verify_pce`'s
  existing `NoVerifierWired` refusal (RFC-0859 §5.2 step 5). Revocation and
  expiry are record states, not resolution errors. This RFC adds no `PceError`
  variant and no `DomError` variant.
- **Scope of RFC-0853 §12.** RFC-0853 §12's separate signed revocation message
  `(compromised_key_id, revocation_epoch, successor_key_id,
signature_by_successor)` and 24-hour grace period govern OCrypt identity and
  session keys — the keys RFC-0853 §12 defines; mission-root key rotation uses
  its signed-successor model (RFC-0854 §8). A `VkRecord` is not an OCrypt key;
  its revocation is the signed manifest record status defined in this section.
  This RFC reuses only RFC-0853 §12's non-retroactive rule.
- **Compromised VK signing key.** For a single-key authority, the VK signing
  key derives from `mission_root_key`; single-key recovery rotates the mission
  root key per RFC-0853 §12 (successor linkage). For a multi-key authority,
  recovery is the creator issuing a replacement `VkSigningContext` with a higher
  `issued_epoch` and a new authorized key set (RFC-0854p-b §2). This RFC defines
  no separate VK-signing-key successor message. Because the manifest preimage
  does not bind the context (RFC-0854p-b §2, §5), a replacement that keeps the
  same key layout and `threshold` still verifies correctly chained manifests
  signed with a retained key; raising `threshold` refuses same-layout manifests
  whose valid slot count is below the new threshold (`InsufficientSignatures`),
  while lowering `threshold` accepts same-layout manifests meeting the new
  threshold. A replacement that changes the key count refuses format or count by
  `VersionContextMismatch` or `SignerCountMismatch`; a same-count key-value or
  slot-position change refuses the affected `Some` slot by `InvalidSignature`
  and leaves unaffected slots verifying. Under format `0x0002`, only a `Some`
  slot relying on a removed, replaced or moved key fails by `InvalidSignature`
  while unaffected slots keep verifying; under a single-key authority a
  replacement changing `signing_keys[0]` keeps format `0x0001` and makes an
  old-key format-`0x0001` manifest fail `InvalidSignature`. Retiring a
  compromised key therefore requires removing it from `signing_keys`; a
  `threshold` raise alone does not deny a retained key's slot.
- **Shipped status.** Revocation is the signed `status = 0x01` record state; `VkRecord::state_at` classifies it and `resolve_vk_manifest` omits it and sets `expires_at` to the earlier present bound (§8 step 9) in `crates/octo-network/src/dot/pce/vk.rs`.

### 8. Distribution and Resolution

**Carrier.** A `VkManifest` is distributed as a DGP gossip object
(RFC-0852 §3):

```rust
/// DGP object type allocated by RFC-0854p-a §8 (RFC-0852 §3 records
/// `VkManifest = 0x0009`, narrowing the reserved range to 0x000B-0xFFFF).
const GOSSIP_OBJECT_TYPE_VK_MANIFEST: u16 = 0x0009;
```

- The object's payload bytes are the canonical manifest bytes (§3) of at most
  16_781_587 bytes for format `0x0001` and at most 16_782_567 bytes for format
  `0x0002`; the DGP `VkManifest = 0x0009` payload bound is 16_782_567 bytes. The
  object is gossiped in the `MISSION` domain with the manifest's `mission_id`.
- RFC-0852 §3 records `VkManifest = 0x0009`; `dgp::object::GossipObjectType::VkManifest`
  carries it and `from_u16(0x0009)` returns it.
- A relay MAY forward manifest bytes without verifying them; a node that
  consumes a manifest MUST run the resolution procedure below.

```rust
/// Caller-held record of the last accepted manifest (RFC-0854p-a §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedVkManifest {
    pub vk_root: [u8; 32],
    pub epoch: u64,
}
```

```rust
/// Successful resolution output (RFC-0854p-a §8).
#[derive(Debug, Clone)]
pub struct ResolvedVk {
    pub registry: VerifierRegistry,
    /// The value the caller stores as `last_accepted`:
    /// `AcceptedVkManifest { vk_root: manifest.vk_root, epoch: manifest.epoch }`
    pub accepted: AcceptedVkManifest,
}
```

**Resolution procedure** (`resolve_vk_manifest`). Given the manifest bytes, the
verifier's mission context (`network_id`, `mission_id`), the provisioned
`ProvisionedVkAuthority` (RFC-0854p-b §2), so `resolve_vk_manifest` takes
`&ProvisionedVkAuthority` instead of `vk_signing_public_key: &[u8; 32]` (the
single-key authority is the exact generalization of the old input), the shared
`current_epoch`, and the last accepted manifest
`last_accepted: Option<AcceptedVkManifest>` (its `vk_root` and `epoch`; `None`
when the node holds no accepted manifest), a verifying node MUST apply these
steps in order:

```text
1. Decode the manifest DCS struct: field ids 1-8 in order, version is 0x0001 or
   0x0002 (other values Malformed), no trailing bytes,
   1 <= records.len() <= MAX_VK_RECORDS, every record valid per §2
   ............................ Err(Malformed / TooManyRecords / ...)
2. Compare manifest.network_id and manifest.mission_id to the mission context
   ............................................................ Err(Malformed)
3. Verify the signature: require the manifest version to match the authority
   kind (0x0001 for a single-key authority, 0x0002 for a multi-key authority;
   mismatch is VersionContextMismatch), then apply RFC-0854p-b §5's
   signature-count and threshold rule. Format 0x0001 keeps the
   "cipherocto/vk/manifest/v1" domain tag and fields-1-7 preimage verified with
   authority.signing_keys[0]; format 0x0002 uses VK_MANIFEST_V2_SIGNING_DOMAIN
   and the fields-1-7 preimage of RFC-0854p-b §5, requires
   signatures.len() == signing_keys.len() (else SignerCountMismatch), and
   requires at least threshold valid slots (else InsufficientSignatures).
   .. Err(VersionContextMismatch / SignerCountMismatch / InvalidSignature / InsufficientSignatures)
4. Recompute vk_root from the records (§4) and compare to manifest.vk_root
   ............................................................ Err(CommitmentMismatch)
5. Check record order is ascending (proof_system_id, vk_version) and no
   duplicate pair ............................................... Err(Malformed / DuplicateRecord)
6. Check per-system invariants: validity range non-empty (§2), no overlap
   (§6), revoked record bounds (§7), and for every proof_system_id = 0x0001
   record RFC-0854p-b §6's STWO structural validation
   ........ Err(InvalidValidityRange / EntryOverlap / Malformed / InvalidStwoVerificationKey)
7. Chain check against last_accepted:
   - last_accepted is None: require manifest.previous_vk_root == None,
     else Err(PreviousRootMismatch)
   - last_accepted is Some(p): require
     manifest.previous_vk_root == Some(p.vk_root) (else PreviousRootMismatch)
     AND manifest.epoch > p.epoch (else NonMonotonicEpoch)
8. Classify every record at current_epoch, in this precedence order:
   a. status == 0x01 and current_epoch >= revoked_at_epoch.t -> Revoked, omit
   b. current_epoch < valid_from_epoch -> NotYetActive, omit
   c. valid_until_epoch is Some(t) and current_epoch >= t -> Expired, omit
   d. otherwise -> Active, include
9. Build VerifierRegistry entries keyed by proof_system_id from the Active
   records, setting verification_key, registered_at = manifest.epoch and
   expires_at = valid_until_epoch.or(revoked_at_epoch) when status == 0x01
   (the record is Active only until the earlier present bound; §7 enforces
   valid_until_epoch <= revoked_at_epoch when present) else valid_until_epoch;
   the backend field per RFC-0859
   §5.6 is set by the caller, not by the manifest
```

Steps 1–7 are refusals and stop resolution before a registry is built (the
caller's existing registry is left untouched). Step 8 omissions (Revoked,
NotYetActive, Expired) are not errors; a system with no Active record simply has
no registry entry. `version` is the format version (`0x0001` single-key
authority, `0x0002` multi-key threshold authority, selected by the provisioned
authority kind; RFC-0854p-b §5, §3), not a sequence number: **manifest ordering is the `previous_vk_root` chain plus the
strictly increasing `epoch`** (`AcceptedVkManifest { vk_root, epoch }`). A node
holding an accepted manifest accepts a successor only when its
`previous_vk_root` equals the held `vk_root` and its `epoch` is strictly
greater; a node holding no manifest accepts only `previous_vk_root = None`.
Because `epoch` strictly increases along the chain and the successor commits
the predecessor's `vk_root`, a superseded manifest cannot be replayed onto a
newer accepted root; a fresh authority-signed manifest can still reintroduce an
earlier key set under a new epoch. A signer that
reuses one `previous_vk_root` for two different manifests produces two valid
signatures with the same predecessor; a verifier that already holds one refuses
the other because its `previous_vk_root` does not equal the held `vk_root`.
Forking the chain is possible for the signing authority — a single-key
authority's `mission_root_key` holder, or a multi-key authority's quorum of at
least `threshold` authorized keys — because that authority is the signer;
detection and refusal remain the root and epoch comparison of §8 step 7, not
prevention of the fork. Within a step that names several `VkError` variants, the
listed order is the precedence.

- **Admission output.** `resolve_vk_manifest` returns
  `ResolvedVk { registry: VerifierRegistry, accepted: AcceptedVkManifest }`, or a
  `VkError`; `registry` (RFC-0859 §10) is built only from Active records. On
  success the caller MUST advance `last_accepted` to
  `resolved.accepted` (= `AcceptedVkManifest { vk_root: manifest.vk_root, epoch: manifest.epoch }`),
  including when the manifest has zero Active records, so the next manifest's
  chain check uses this manifest. A failed resolution MUST NOT mutate the
  caller's registry or `last_accepted`.
- **Epoch-boundary re-resolution is mandatory.** `evict_expired(current_epoch)`
  removes expired entries but never inserts an incoming rotated record. A node
  MUST run `resolve_vk_manifest` with the shared `current_epoch` on the current
  manifest for each admission epoch, or precompute a registry for the epoch
  span and replace it at the boundary, before `verify_pce`; reusing a cached
  registry past its next `valid_from_epoch`/`valid_until_epoch`/`revoked_at_epoch`
  boundary without re-resolution is a violation. For a revoked record still
  before its revocation epoch, `expires_at` is the earlier present bound of
  `valid_until_epoch` and `revoked_at_epoch`, so `evict_expired` removes the
  entry at its first inactive epoch even without a fresh resolution, but it does
  not install a successor record.
- **Registry keying is unchanged.** `VerifierRegistry` keeps one entry per
  `proof_system_id` (RFC-0859 §10); the no-overlap invariant of §6 is what makes
  that representation complete.
- **Shipped status.** `VkManifest`, `resolve_vk_manifest` and
  `GOSSIP_OBJECT_TYPE_VK_MANIFEST` are implemented in
  `crates/octo-network/src/dot/pce/vk.rs` and
  `crates/octo-network/src/dgp/object.rs`.

### 9. Lifecycle Requirements

A VK record has a deterministic, statelessly evaluated state at a given
`current_epoch`. Classification follows §8 step 8 in strict precedence order
(Revoked first, then NotYetActive, then Expired, then Active); `valid_until_epoch
= None` means no expiry bound:

```rust
/// Point-in-time record state at current_epoch (RFC-0854p-a §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VkRecordState {
    NotYetActive, // current_epoch < valid_from_epoch
    Active,       // valid_from_epoch <= current_epoch and not yet revoked/expired
    Expired,      // valid_until_epoch is Some(t) and current_epoch >= t
    Revoked,      // status == 0x01 and current_epoch >= revoked_at_epoch
}

impl VkRecord {
    /// Requires a record that passed §2 validation (status 0x01 implies
    /// revoked_at_epoch is Some). An unvalidated record still returns a
    /// classification without panicking.
    pub fn state_at(&self, current_epoch: u64) -> VkRecordState {
        if self.status == 0x01
            && self.revoked_at_epoch.is_some_and(|t| current_epoch >= t)
        {
            VkRecordState::Revoked
        } else if current_epoch < self.valid_from_epoch {
            VkRecordState::NotYetActive
        } else if self.valid_until_epoch.is_some_and(|t| current_epoch >= t) {
            VkRecordState::Expired
        } else {
            VkRecordState::Active
        }
    }
}
```

```mermaid
stateDiagram-v2
    [*] --> Classified: state_at(current_epoch)
    state Classified <<choice>>
    Classified --> Revoked: status = 0x01 and current_epoch >= revoked_at_epoch
    Classified --> NotYetActive: current_epoch < valid_from_epoch
    Classified --> Expired: valid_until_epoch = Some(t) and current_epoch >= t
    Classified --> Active: otherwise
    Active --> [*]
    NotYetActive --> [*]
    Expired --> [*]
    Revoked --> [*]
```

| State        | Guard (evaluated in precedence order)                                               | Side Effect at `current_epoch`                                                                                                                                                                                                    | Signing Requirement |
| ------------ | ----------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| Revoked      | `status = 0x01` and `current_epoch >= revoked_at_epoch`                             | omitted; no registry entry                                                                                                                                                                                                        | manifest signed     |
| NotYetActive | not Revoked and `current_epoch < valid_from_epoch`                                  | omitted; no registry entry                                                                                                                                                                                                        | manifest signed     |
| Expired      | not Revoked/NotYetActive and `valid_until_epoch = Some(t)` and `current_epoch >= t` | omitted; no registry entry                                                                                                                                                                                                        | manifest signed     |
| Active       | not Revoked/NotYetActive/Expired (including `valid_until_epoch = None`)             | selected into `VerifierRegistry`; for `status = 0x01`, `expires_at` is the earlier present bound of `valid_until_epoch` and `revoked_at_epoch` (`Some(revoked_at_epoch)` if `valid_until_epoch = None`), else `valid_until_epoch` | manifest signed     |

For a record with `status = 0x01`, a `current_epoch` in
`[valid_from_epoch, revoked_at_epoch)` is Active until the earlier present
bound of `valid_until_epoch` and `revoked_at_epoch`, preserving
non-retroactivity. A record revoked at or before its `valid_from_epoch` is
NotYetActive before the revocation epoch and Revoked from that epoch onward, so
it never becomes active.

- **Liveness check:** none; validity is evaluated from `current_epoch`, not
  heartbeat.
- **Recovery semantics:** a node holding a stale manifest resolves again when
  it receives a newer manifest whose `previous_vk_root` matches its stored
  `vk_root`. A node that missed the intermediate manifest cannot complete the
  chain from the successor alone; it MUST obtain the predecessor first, using
  the `VkManifestFetch = 0x000A` chain-fetch procedure of RFC-0854p-b §3.
  There is no partial acceptance.
- **Time bounds:** epoch-bounded only; `valid_from_epoch` and `valid_until_epoch`
  are shared logical epochs, not wall-clock time.

### 10. Determinism Requirements

All hashes, key derivations and selection rules are Class A: `BLAKE3`,
`HKDF-BLAKE3` and `Ed25519` verification are deterministic given the candidate
manifest or context bytes, the provisioned `ProvisionedVkAuthority`, the caller
mission context, the held context/chain state (`last_accepted`) and
`current_epoch` (RFC-0854p-b §8). Resolution MUST NOT consult local
time, network order, or the arrival order of manifests: given those inputs, two
nodes MUST build byte-identical `VerifierRegistry` entries for the
resolution-determined fields (`proof_system`, `verification_key`,
`registered_at`, `expires_at`) — excluding the caller-set local `backend`
handle — or fail with the same `VkError`. Signature verification is Class A;
signing is Class B and is never consensus-ordered.

### 11. RFC-0008 Execution Class Mapping

| Operation                            | Class   | Rationale                                   |
| ------------------------------------ | ------- | ------------------------------------------- |
| `VkRecord` / `VkManifest` DCS encode | Class A | Canonical byte encoding                     |
| `vk_root` Merkle computation         | Class A | Domain-separated BLAKE3, consensus-critical |
| `vk_signing_seed` derivation         | Class A | Deterministic HKDF-BLAKE3                   |
| Ed25519 manifest signature verify    | Class A | Consensus-critical authentication           |
| Ed25519 manifest signature sign      | Class B | Deterministic but not consensus-ordered     |
| Active-record selection at epoch     | Class A | Deterministic from manifest + epoch         |
| Manifest gossip forwarding           | Class C | Network timing and redundancy are random    |

### 12. Error Handling

```rust
/// VK lifecycle refusal (RFC-0854p-a §12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VkError {
    Malformed(String),
    TooManyRecords { actual: usize, limit: usize },
    VerificationKeyTooLarge { actual: usize, limit: usize },
    DuplicateRecord { proof_system_id: u16, vk_version: u32 },
    EntryOverlap { proof_system_id: u16 },
    InvalidValidityRange { proof_system_id: u16, vk_version: u32 },
    CommitmentMismatch { expected: [u8; 32], actual: [u8; 32] },
    InvalidSignature,
    UnknownProofSystem(u16),
    PreviousRootMismatch { expected: [u8; 32], actual: [u8; 32] },
    NonMonotonicEpoch { expected_greater_than: u64, actual: u64 },
    VersionContextMismatch { manifest_version: u16 },
    SignerCountMismatch { expected: usize, actual: usize },
    InsufficientSignatures { valid: usize, threshold: usize },
    InvalidStwoVerificationKey { vk_version: u32 },
    ChainFetchLimit { limit: usize },
}
```

`KeyRevoked` and expiry are record states (`VkRecordState`, §9), not `VkError`
variants: they cause omission, not resolution failure. `NonMonotonicEpoch` is
returned when a successor manifest's `epoch` is not strictly greater than
`last_accepted.epoch` (§8 step 7). The final five variants are added by
RFC-0854p-b §10.

Every variant returned by `resolve_vk_manifest` is a refusal; none is
recoverable by retry with the same inputs. `ChainFetchLimit` is an acquisition
error returned by RFC-0854p-b §3, not by `resolve_vk_manifest`, and a later
fresh acquisition is allowed. `VkError` does not replace `PceError`: a
resolution failure prevents building a `VerifierRegistry`, which then surfaces
through `verify_pce`'s existing refusal order (RFC-0859 §5.2), including
`NoVerifierWired` when a required system has no active record.

### 13. Superseded RFC-0854 and RFC-0852 Sentences (and RFC-0853 §12 Scope)

The acceptance edit applied the following deletions and replacements to
RFC-0854 §7/§8 and its §Test Vectors, and to RFC-0852 §3:

| Document               | Superseded sentence (summary)                                                                                                                                   | Replacement applied                                                                                                                                                                                           |
| ---------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0854 §7            | "Bit positions: STWO=0x0100, RiscZero=0x0200, SP1=0x0400, Winterfell=0x0800, Halo2=0x1000, Groth16=0x2000, PLONK=0x4000, Cairo=0x8000."                         | Deleted. RFC-0851 §5 owns GDP capability bits (`AIExecution=0x0100` … `MissionCoordinator=0x0800`); no per-proof-system bit is allocated. VK advertisement is the signed manifest of this RFC.                |
| RFC-0854 §8            | "VK Distribution … commits VKs in Merkle trees under `capabilities_root`"                                                                                       | Replaced with a pointer to this RFC's `vk_root` Merkle commitment (§4) and manifest carrier (§8).                                                                                                             |
| RFC-0854 §8            | "planned rotation uses a dual-verification period (old + new VK accepted) with a configurable transition window"                                                | Replaced with §6's non-overlapping epoch-bounded rotation; no dual-verification window.                                                                                                                       |
| RFC-0854 §8            | "Revocation is planned over DGP gossip (RFC-0852) when available; no revocation path is shipped."                                                               | Replaced with §7's signed revocation record; gossip is the manifest carrier (§8).                                                                                                                             |
| RFC-0854 §8            | `HKDF-BLAKE3(mission_root_key, "dps:vk:sign:v1", mission_id, 32)` (read per RFC-0853 §1.1's `(salt, ikm, info, length)` order)                                  | Replaced with the named-argument derivation of §5 (`salt = "cipherocto/dps/vk/sign/v1"`, `ikm = mission_root_key`, `info = mission_id`, `length = 32`).                                                       |
| RFC-0852 §3            | "`0x0009-0xFFFF`: Reserved for future use" (GossipObjectType)                                                                                                   | `VkManifest = 0x0009` is recorded (§8).                                                                                                                                                                       |
| RFC-0854 §Test Vectors | `proof_blob = [0x00; 1_048_577]` expects `ProofBlobTooLarge { actual: 1_048_577, limit: 1_048_576 }`                                                            | Updated to RFC-0859 §2.2's `MAX_PROOF_BLOB_SIZE = 16_777_216`: `proof_blob = [0x00; 16_777_217]`, `actual: 16_777_217`, `limit: 16_777_216`.                                                                  |
| RFC-0853 §12           | "Publish a signed revocation message containing `(compromised_key_id, revocation_epoch, successor_key_id, signature_by_successor)`" and "24 hours" grace period | Not superseded: this row records scope. RFC-0853 §12 governs OCrypt identity/session/mission-root keys; a `VkRecord` is revoked by the signed manifest status of §7. Only the non-retroactive rule is reused. |
| RFC-0859 §5.6.1        | "It is distributed by the VK management amendment (RFC-0854p-a)"                                                                                                | Already defers to this RFC; no change required.                                                                                                                                                               |

The same acceptance edit aligns RFC-0854 §Security (the VK-compromise and
backend-compromise rows) and §Forward Compatibility (backend migration) with the
replaced §8, so no withdrawn dual-verification window remains in RFC-0854.

## Performance Targets

| Metric                                            | Target     | Notes                                                                                                        |
| ------------------------------------------------- | ---------- | ------------------------------------------------------------------------------------------------------------ |
| `vk_root` computation (64 records)                | < 5 ms     | BLAKE3 over at most 16_781_587 bytes (format `0x0001`) or 16_782_567 bytes (format `0x0002`; RFC-0854p-b §5) |
| Manifest signature verification (format `0x0001`) | < 5 ms     | Single-key target: one Ed25519 verify (RFC-0853 §Performance Targets)                                        |
| Manifest signature verification (format `0x0002`) | < 80 ms    | Multi-key target: up to 16 slot verifies (RFC-0854p-b §Performance Targets)                                  |
| Active-record selection at epoch                  | O(records) | Linear scan; at most 64 records                                                                              |
| Inclusion proof verification                      | O(log n)   | At most 6 internal hashes for 64 records; cap 32 siblings                                                    |

## Implicit Assumptions Audit

| Assumption                                                                                                                | Where Relied Upon          | Blast Radius if False                                                                                                                                                                                                  | Mitigation / Status                                                                                                                                                                                                                                                                                                                                              |
| ------------------------------------------------------------------------------------------------------------------------- | -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The provisioned `ProvisionedVkAuthority` is the mission's VK signing authority from the creator-signed `VkSigningContext` | §5, §Roles and Authorities | High: a forged provisioning context accepts attacker manifests or misprovisioning grants signing authority                                                                                                             | Accepted risk for the verifier: resolution verifies under the creator-signed provisioning context (RFC-0854p-b §2); a single-key authority's key equals the derived key and a compromised `mission_root_key` is total authority for it, while multi-key keys are independently generated and creator-authorized, and replacement is a new creator-signed context |
| Verifiers share one `current_epoch` per admission decision                                                                | §6                         | High: nodes could select different active records and split verification                                                                                                                                               | RFC-0859 §5.4 already makes the shared epoch a consensus input; this RFC restates the dependency without redefining it                                                                                                                                                                                                                                           |
| The VK signing authority is delivered to the verifier as a creator-signed `VkSigningContext` (RFC-0854p-b §2)             | §5, §8                     | High: a forged VK signing authority lets an attacker sign manifests accepted by the verifier                                                                                                                           | Replaced with RFC-0854p-b §2's creator-signed provisioning context and its verification procedure (still specified-not-shipped until an implementation mission lands)                                                                                                                                                                                            |
| A manifest's `previous_vk_root` and strictly increasing `epoch` form a single chain                                       | §6, §8                     | Medium: the signing authority — a single-key `mission_root_key` holder, or a multi-key quorum of at least `threshold` authorized keys — can publish two divergent manifests from one predecessor, causing equivocation | First-manifest rule and root/epoch comparison (`PreviousRootMismatch`, `NonMonotonicEpoch`); not prevented because the signing authority is the authority                                                                                                                                                                                                        |
| Logically `current_epoch` approximates the moment a key should stop verifying proofs                                      | §6, §7                     | Medium: during an epoch that straddles an offline rotation, a proof made under the incoming key before the epoch may fail                                                                                              | Admission uses the epoch, not wall-clock time, so all nodes agree; the prover MUST produce proofs under the active record at `current_epoch`                                                                                                                                                                                                                     |
| RFC-0127 `Blob` framing is used for `verification_key`                                                                    | §2                         | Medium: a decoder using a different length framing reads the wrong VK                                                                                                                                                  | RFC-0127 is Accepted; the field encoding is pinned in the §2 table                                                                                                                                                                                                                                                                                               |
| RFC-0852 records `VkManifest = 0x0009` (§3)                                                                               | §8                         | Low: the carrier value is unassigned and a different allocation could collide                                                                                                                                          | Recorded at acceptance (§13); the manifest bytes and resolution do not depend on the carrier id                                                                                                                                                                                                                                                                  |

## Security Considerations

- **Proof forgery via a malicious VK.** A manifest is accepted only when its
  signature verifies under the creator-signed provisioning context's
  `ProvisionedVkAuthority` (RFC-0854p-b §2): a single-key authority's key equals
  the key derived from `mission_root_key` (§5), where a compromised
  `mission_root_key` is total authority, while multi-key keys are independently
  generated and creator-authorized and replacement is a new creator-signed
  context; accepting a manifest from an unverified source lets an attacker
  install a key that verifies forged proofs. §8 step 3 MUST run before any
  `VerifierRegistry` is built.
- **Equivocation.** Two manifests from one `previous_vk_root` are both valid
  signatures by the same authority; this RFC detects divergence by root
  comparison (§8 step 7) and does not prevent it. A node MUST NOT accept a
  manifest whose `previous_vk_root` does not match its stored chain.
- **Replay of superseded manifests.** A manifest must match the stored
  `vk_root` and carry a strictly greater `epoch` (`PreviousRootMismatch`,
  `NonMonotonicEpoch`), so an expired or revoked key set cannot be reinstated
  by replaying its signed manifest; a fresh authority-signed manifest may still
  rotate back to an earlier key set under a new epoch.
- **Old-key acceptance after rotation.** The non-overlap invariant (§6) removes
  dual-verification: once `current_epoch >= valid_until_epoch`, the outgoing
  record is Expired (omitted) and only the incoming record is Active. A proof
  produced under a retired key is refused as `NoVerifierWired` only if the
  system has no active record, otherwise the backend rejects the proof against
  the new VK. A node MUST re-resolve at the epoch boundary (§8); otherwise the
  old registry may still hold the outgoing key after `evict_expired` removed
  nothing or removed it without installing the successor.
- **Revoked key retained in a cached registry.** For a record revoked at
  `t`, `expires_at` is the earlier present bound of `valid_until_epoch` and
  `t` (§8 step 9), so `evict_expired(current_epoch)` removes it at its first
  inactive epoch; mandatory epoch-boundary re-resolution replaces the whole
  registry.
- **Retroactive revocation.** A compromised key's retroactive proofs are not
  revoked by this RFC (RFC-0853 §12's rule); revocation applies from
  `revoked_at_epoch`. This is deliberate and is a residual risk.
- **Denial of service.** A manifest is bounded at 16_781_587 bytes (format
  `0x0001`) or 16_782_567 bytes (format `0x0002`, RFC-0854p-b §5) with at most
  64 records and 256 KiB per key; the decoder refuses larger inputs before
  allocating. An attacker can still flood gossip with unsigned manifests; in
  format `0x0001` §8's signature and chain checks drop them after one Ed25519
  verify, while a format-`0x0002` manifest costs up to 16 verifies.
- **STWO VK content.** Every STWO record's `verification_key` is structurally
  validated at manifest admission (§8 step 6) per RFC-0854p-b §6 and refuses
  the manifest with `InvalidStwoVerificationKey`; proof-time program equality
  stays with the backend.
- **Determinism violations.** None are introduced by the manifest format; the
  only nondeterministic input is `current_epoch`, which RFC-0859 §5.4 already
  requires to be shared.

## Adversary Analysis

### Decision Table

| Decision                                                                                                                   | Q1 Beneficiary                                                               | Q2 Cost to Attacker                                                                                                                                                                                                                             | Q3 Gain if Successful                                    | Q4 Defense (cost to legit op)                                                                                                                                                    | Q5 Residual Risk                                                                                                                                                                                                                                                        |
| -------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Accept a VK manifest only with an Ed25519 signature by the signing authority                                               | A mission member or coordinator impersonator seeking arbitrary accepted keys | For the single-key authority, one Ed25519 signature plus the `mission_root_key` secret (compromise of the root key); for the multi-key authority, `threshold` distinct independent keys                                                         | Install a VK that verifies forged proofs for the mission | Manifest signature check before registry construction; one verify per manifest for format `0x0001`, up to 16 verifies for format `0x0002`                                        | Acceptable: for the single-key authority `mission_root_key` compromise is total authority by design; a multi-key authority requires `threshold` distinct independent keys; recovery for either kind is a creator-signed replacement `VkSigningContext` (RFC-0854p-b §2) |
| Non-overlapping `[valid_from_epoch, valid_until_epoch)` ranges per system                                                  | A prover trying to keep a retired key usable past its epoch                  | Submitting a proof under a record whose interval excludes `current_epoch` is refused deterministically                                                                                                                                          | Keep verifying proofs with an old VK                     | Deterministic state classification (`EntryOverlap`; Expired/Revoked omitted, §9); no dual-verification window                                                                    | Acceptable: proofs must target the active VK at the shared epoch                                                                                                                                                                                                        |
| Revocation effective from `revoked_at_epoch` and non-retroactive                                                           | A holder of a compromised VK trying to reuse pre-revocation proofs           | Pre-revocation proofs remain valid only up to the revocation epoch                                                                                                                                                                              | Reuse a stolen key before revocation takes effect        | Epoch-bounded effectiveness; state Revoked (omitted) from the epoch onward; `expires_at` is the earlier present bound of `valid_until_epoch` and `revoked_at_epoch`; chain check | Acceptable residual: proofs accepted before the revocation epoch are not re-judged (RFC-0853 §12)                                                                                                                                                                       |
| `previous_vk_root` chain and epoch check                                                                                   | A peer replaying an old manifest                                             | Producing a manifest whose `previous_vk_root` matches the node's stored root and whose `epoch` is greater requires the signing authority (a single-key `mission_root_key` holder or a multi-key quorum of at least `threshold` authorized keys) | Reinstate an expired or revoked key set                  | Chain and epoch comparison in §8 step 7 (`PreviousRootMismatch`, `NonMonotonicEpoch`)                                                                                            | Acceptable: a single-key `mission_root_key` holder or a multi-key quorum of at least `threshold` authorized keys can fork (documented) but matched roots and epochs are deterministic                                                                                   |
| Bounded manifest (64 records, 256 KiB per key, 16_781_587 bytes for format `0x0001`, 16_782_567 bytes for format `0x0002`) | A gossip flooder or memory-exhaustion attacker                               | Crafting a valid manifest requires signature; flooding unsigned ones costs bandwidth                                                                                                                                                            | Memory exhaustion on a verifying node                    | Decoder refuses over-bound input before allocating; unsigned manifests fail after one verify for format `0x0001`, up to 16 verifies for format `0x0002`                          | Acceptable: bounds keep per-manifest state bounded                                                                                                                                                                                                                      |

## Compatibility

Per `docs/BLUEPRINT.md` (Compatibility) the tree is pre-production: this RFC
introduces a clean break, not a compatibility window.

- **No fleet migration.** There is no shipped VK registry commitment, so
  nothing is dual-written and no retired-key compatibility window exists.
- **Relation to RFC-0854.** RFC-0854 remains the proof substrate; the §13
  sentences were deleted at acceptance and §8 points to this RFC.
- **Relation to RFC-0859.** RFC-0859 §5.6.1 already defers VK distribution to
  this RFC, and its §10 registry keeps one `VerifierEntry` per `proof_system_id`.
  This RFC's non-overlap invariant makes that shape sufficient without changing
  RFC-0859's registry map.
- **Forward compatibility.** `ProofSystemId` is extensible through
  RFC-0854/RFC-0859's reserved allocation range; a future allocated system id
  is accepted by a `0x0001` manifest once the system is registered, without a
  manifest format change. A change of signing authority kind also selects a
  manifest version: `0x0002` is the threshold format (RFC-0854p-b §5), while a
  later `VkRecord` or `VkManifest` field addition bumps the version again, and
  `vk_root` is versioned by that format `version`.

## Test Vectors

### Manifest Test Vector

Unsigned manifest (fields 1–7): `version = 0x0001`, `network_id = 0x00000001`,
`mission_id = [0x11; 32]`, `epoch = 7`, `previous_vk_root = None`, and two
records:

1. `proof_system_id = 0x0001` (STWO), `vk_version = 1`,
   `verification_key = [0xAA, 0xBB, 0xCC]`, `status = 0x00` Active,
   `valid_from_epoch = 0`, `valid_until_epoch = Some(100)`,
   `revoked_at_epoch = None`;
2. `proof_system_id = 0x0002` (RiscZero), `vk_version = 1`,
   `verification_key = [0xDD, 0xEE]`, `status = 0x00` Active,
   `valid_from_epoch = 0`, `valid_until_epoch = None`,
   `revoked_at_epoch = None`.

Computed values (independent `blake3` implementation):

| Item                     | Value / Length                                                                                                                           |
| ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------- |
| Record 1 DCS bytes       | 60 bytes; hex `00000001000100000002000000010000000300000003aabbcc0000000400000000050000000000000000000000060100000000000000640000000700` |
| Record 2 DCS bytes       | 51 bytes; hex `00000001000200000002000000010000000300000002ddee000000040000000005000000000000000000000006000000000700`                   |
| `leaf_hash` record 1     | `c217150d62fbbdbfd3288ac52c7e3982a8999e062bf818580c13e063a095d1a5`                                                                       |
| `leaf_hash` record 2     | `e6ad4d3dac2daf6bcffed9a943e60dbf03b2707c436b9f58705aa0d845be1f2e`                                                                       |
| `vk_root`                | `5fa7b99c0e81096ed19d414f778591219770350c3d18bd888b6c406e09fe199e`                                                                       |
| Unsigned manifest length | 222 bytes                                                                                                                                |
| Unsigned manifest BLAKE3 | `6da6c65f970207ee6d45521717486da69a879ced78f4bafc5269b0acec7543b5`                                                                       |
| Signing preimage length  | 247 bytes (25-byte tag + 222)                                                                                                            |
| Signing preimage BLAKE3  | `04a78c8bb28e403c7650583530b64f4291cd22eb706ce188a9259b32aa5c2c03`                                                                       |
| Full manifest length     | 290 bytes (unsigned 222 + field 8: 4-byte id + 64-byte signature)                                                                        |

**Derivation notes for the vector.** Record 1's field 6 is `01` followed by
`0000000000000064` (100); its field 7 is `00`. Record 2's fields 6 and 7 are
each `00`. The `vk_root` is `internal(leaf_hash(record 1), leaf_hash(record 2))`
because two leaves split at `k = 1`. The inclusion proof for record 2 has
`record_index = 1` and `siblings = [leaf_hash(record 1)]`, reconstructing
`internal(leaf1, leaf2) = vk_root`.

**Effect of RFC-0854p-b §6.** This vector is a codec, `vk_root` and signature
vector; record 1's `verification_key = [0xAA, 0xBB, 0xCC]` does not decode as
RFC-0859 §5.6.1's STWO struct, so under §6 its STWO record 1 fails admission
with `InvalidStwoVerificationKey { vk_version: 1 }`. Every shipped test in
`dot/pce/vk.rs` that resolves a STWO record with a non-conformant key is updated
to a conformant key (the RFC-0854p-b §Test Vectors STWO Verification-Key
Vector) or to expect `InvalidStwoVerificationKey`:
`resolve_success_chain_and_epoch_boundary`,
`failed_resolution_leaves_caller_registry_and_last_accepted_untouched`,
`revocation_vectors` and `rotation_boundary_at_epoch_e`
(`resolve_refusals_and_context_checks` refuses before step 6 and needs no
change). The codec/`vk_root` vector bytes stay unchanged. In the Rotation and
Revocation Refusal Vectors below, rows whose expected outcome is an accepted or
`Ok` result (state `Active` accepted, the `Revoked`/`Expired` omissions that
resolve without failing, and the zero-Active `Ok(ResolvedVk)`) carry a
conformant STWO key, or are taken to name a non-STWO `proof_system_id`, when
their record is STWO so they still resolve after RFC-0854p-b §6.

### Rotation and Revocation Refusal Vectors

| Case                                                                                                                                                | Input                                   | Expected                                                                                |
| --------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- | --------------------------------------------------------------------------------------- |
| Record with `valid_until_epoch = Some(0)` and `valid_from_epoch = 0`                                                                                | One STWO record, zero-length range      | `InvalidValidityRange`                                                                  |
| Two STWO records (vk_version 1, 2) covering `[0, 100)` and `[99, 200)`                                                                              | Overlapping intervals                   | `EntryOverlap`                                                                          |
| Two STWO records with the same `vk_version = 1`                                                                                                     | Duplicate pair in one manifest          | `DuplicateRecord`                                                                       |
| A `status = 0x01` record, `vk_version = 1`, `valid_from_epoch = 0`, `valid_until_epoch = None`, `revoked_at_epoch = Some(5)` at `current_epoch = 5` | Manifest valid at epoch 5               | State `Revoked`, omitted (no registry entry); resolution does not fail                  |
| Same record at `current_epoch = 4`                                                                                                                  | Revocation not yet effective            | State `Active`, accepted, `expires_at = Some(5)`                                        |
| Successor manifest with `previous_vk_root` not equal to stored `vk_root`                                                                            | `last_accepted = Some(held)`            | `PreviousRootMismatch`                                                                  |
| Successor manifest with `previous_vk_root == held.vk_root` but `epoch <= held.epoch`                                                                | Chained manifest epoch not increasing   | `NonMonotonicEpoch`                                                                     |
| A `status = 0x01` record, `valid_from_epoch = 0`, `valid_until_epoch = Some(5)`, `revoked_at_epoch = Some(10)` at `current_epoch = 3`               | Active before both bounds               | State `Active`, `expires_at = Some(5)`                                                  |
| Same record at `current_epoch = 5`                                                                                                                  | `valid_until` reached before revocation | State `Expired`, omitted (no registry entry)                                            |
| Successful resolution of a manifest with zero Active records                                                                                        | All records omitted by §8 step 8        | `Ok(ResolvedVk)` with empty registry; `last_accepted` advances to its `vk_root`/`epoch` |
| First manifest (`last_accepted = None`) carrying `previous_vk_root = Some(...)`                                                                     | No accepted predecessor                 | `PreviousRootMismatch`                                                                  |

## Alternatives Considered

| Approach                                                         | Pros                                         | Cons                                                                                                 |
| ---------------------------------------------------------------- | -------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Flat signed list of keys without a Merkle root                   | Simpler; one signature covers all keys       | No membership proof for a single key; a peer cannot compare key sets without the whole manifest      |
| Reuse RFC-0851 §4 Merkle rule (untagged leaves, odd duplication) | One Merkle algorithm across documents        | Untagged leaves allow cross-protocol leaf reuse; odd duplication makes `[a,b]` and `[a,b,b]` collide |
| Dual-verification rotation window                                | Old proofs keep verifying after a key change | A window for a fleet that does not exist (BLUEPRINT §Compatibility); two active keys per system      |
| Revocation as a separate signed message (CRL)                    | Revocation can be small and independent      | Second normative home for key state; revocation and key set can diverge; no chain ordering           |
| Key version as a global counter across systems                   | Simple total order                           | Couples unrelated proof systems; per-system `vk_version` matches RFC-0859 §5.6.1's per-system key    |

## Implementation Phases

### Phase 1: Record and Manifest Codec

- [x] Add `VkRecord` and `VkManifest` DCS encode/decode with the §2–§3 bounds
      and `VkError`
- [x] Add the `vk_root` Merkle computation and inclusion-proof verification (§4)
- [x] Add the §Test Vectors regression test asserting the byte layout and root

### Phase 2: Signing and Resolution

- [x] Add `vk_signing_seed` derivation via RFC-0853 §1.1's HKDF-BLAKE3 and the
      manifest signing preimage (§5)
- [x] Add `resolve_vk_manifest` in the §8 order and the non-overlap invariant (§6)
- [x] Add the `GossipObjectType::VkManifest = 0x0009` value and payload binding (§8)

### Phase 3: Integration and Revocation

- [x] Wire resolved entries into `VerifierRegistry` (`backend` per RFC-0859 §5.6)
- [x] Add revocation refusal tests and the rotation-boundary test at epoch `E`
- [x] Update RFC-0854 §7/§8 and RFC-0852 §3 per §13 on acceptance

## Key Files to Modify

| File                                                             | Change                                                                               |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `crates/octo-network/src/dot/pce/vk.rs` (new)                    | `VkRecord`, `VkManifest`, `VkInclusionProof`, codes, `resolve_vk_manifest`           |
| `crates/octo-network/src/dot/pce/mod.rs`                         | Add `pub mod vk;` and the `VkRecord`/`VkManifest`/`VkError` re-exports               |
| `crates/octo-network/src/dot/pce/error.rs`                       | Add `VkError` (if placed in the PCE error module)                                    |
| `crates/octo-network/src/dot/pce/registry.rs`                    | Accept resolved records; keep one `VerifierEntry` per `proof_system_id`              |
| `crates/octo-network/src/dgp/object.rs`                          | Add `GossipObjectType::VkManifest = 0x0009`                                          |
| `crates/octo-network/src/dps/verifier.rs`                        | Pointer from the suite-keyed DPS registry to this lifecycle (no duplicate key state) |
| `rfcs/accepted/networking/0854-deterministic-proof-substrate.md` | §13 deletions and §8 pointer (applied at acceptance)                                 |
| `rfcs/draft/networking/0852-deterministic-gossip-protocol.md`    | `VkManifest = 0x0009` recorded at acceptance                                         |

## Future Work

The previously listed F1–F5 entries are replaced by pointers to RFC-0854p-b
§2–§7: F1 (manifest chain fetch) is RFC-0854p-b §3's `VkManifestFetch = 0x000A`
procedure; F2 (`vk_roots_root` in `GatewayAdvertisement`) is RFC-0854p-b §4;
F3 (threshold VK signing) is RFC-0854p-b §5; F4 (STWO VK structural validation
at manifest admission) is RFC-0854p-b §6; and F5 (revocation propagation and
superseded-manifest retention) is RFC-0854p-b §7. Remaining open items are
RFC-0854p-b §Future Work: creator key rotation or delegation, FROST-Ed25519
single-signature thresholding, per-mission membership proofs, a negative fetch
response or availability hint, and an epoch-bound manifest heartbeat.

## Rationale

Verification keys are the trust root of every proof a node accepts, and in a
pre-production tree the only defensible design is one where key state is a
deterministic function of a signed manifest and a shared epoch. The manifest
keeps one normative home for key state (no CRL/second path), the domain-tagged
Merkle root gives a compact comparison value and membership proof, the
non-overlapping epoch intervals remove the need for a dual-verification
compatibility window, and the signed-record design reuses RFC-0853 §12's
non-retroactive revocation rule so a proof accepted before revocation is not
re-judged.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-24 | **Initial draft — RFC-0854 verification-key lifecycle amendment.** Defines `VkRecord` and `VkManifest` DCS layouts (§2–§3), the domain-separated RFC 6962 `vk_root` Merkle commitment and inclusion proof (§4), the HKDF-BLAKE3 VK signing key and manifest signature preimage (§5), non-overlapping epoch-bounded rotation with a `previous_vk_root` chain (§6), signed non-retroactive revocation (§7), the `VkManifest = 0x0009` DGP carrier and ordered resolution procedure (§8), lifecycle, determinism, execution classes, `VkError` (§9–§12), and the RFC-0854/RFC-0852 superseded sentences to apply on acceptance (§13), with computed manifest test vectors. Every item is specified and not shipped; no shipped wire shape or code path changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.2.0   | 2026-12-24 | **Round 1 adversarial review fixes.** `version` is fixed at `0x0001` (format version, not a sequence); manifest ordering is the `previous_vk_root` chain plus a strictly increasing `epoch` against `last_accepted: Option<AcceptedVkManifest>`, adding `NonMonotonicEpoch`, refusing a first manifest with a predecessor, and making chains acyclic. The §4 inclusion-proof algorithm is replaced by a top-down direction path folded bottom-up (correct for every index at `n > 2`) with an `n = 3` non-leftmost check vector. §7/§8/§9 make Revoked and Expired record states (`VkRecordState`) that omit a record without failing resolution; precedence is Revoked → NotYetActive → Expired → Active; `expires_at` is `revoked_at_epoch` for a revoked record still before revocation; mandatory epoch-boundary re-resolution installs rotated-in records; `KeyRevoked`/`KeyExpired` errors are removed. `vk_version` is per-manifest unique, not cross-manifest monotonic. Signing-preimage tag length is corrected to 25 bytes; the KDF prose matches RFC-0853 §1.1's salt truncation and named arguments; manifest-signing authority names the provisioned public key and §8 step 3; RFC-0853 §12's scope is stated in §7 and §13; the lifecycle diagram/table cover `None` and `NotYetActive`; `ProofSystemId` extensibility, anchors, refusal vectors, `dot/pce/mod.rs` and version pins are corrected. No shipped wire shape or code path changed.                                                                                                                 |
| 0.2.1   | 2026-12-24 | **Round 2 adversarial review fixes.** `expires_at` for a revoked record is `min(valid_until_epoch, revoked_at_epoch)`, so an earlier expiry is honored and `evict_expired` removes the entry at its first inactive epoch; the refusal vectors add `valid_until < revoked_at` Active/Expired cases. `resolve_vk_manifest` now returns `ResolvedVk { registry, accepted }`; a successful resolution MUST advance `last_accepted = { vk_root, epoch }` even with zero Active records, and a failure MUST NOT mutate either. listed-order precedence within a step is stated. The §13 KDF tag typo, the revoked-before-active NotYetActive sentence, the per-`previous_vk_root` overhead (`179`/`211`), the "cannot cycle back" overclaim, the VK-qualified revocation shipped-status sentence, the RFC-0853 §12 key enumeration and the stale footer opening are corrected. No shipped wire shape or code path changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| 0.2.2   | 2026-12-24 | **Round 3 adversarial review fixes.** The surviving `expires_at = revoked_at_epoch` copies in Security Considerations and the Adversary Decision Table now state the earlier present bound of `valid_until_epoch` and `revoked_at_epoch`, matching §8 step 9/§9; `expires_at` for `None` is written explicitly as `Some(revoked_at_epoch)` (no `Option::min` ambiguity) in step 9, the table and prose; the §9 pre-revocation Active sentence now includes the `valid_from_epoch` lower bound; `ResolvedVk.accepted` is defined as the value stored in `last_accepted`; `state_at` no longer calls `unwrap()` on `revoked_at_epoch`; Version History 0.2.1 wording says listed-order precedence. No shipped wire shape or code path changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 0.2.3   | 2026-12-24 | **Round 4 adversarial review low/meta fixes.** §8 step 9 uses the typed `valid_until_epoch.or(revoked_at_epoch)` (valid because §7 binds any present `valid_until_epoch` to be at most `revoked_at_epoch`); the §9 prose covers `revoked_at_epoch == valid_from_epoch`; `VkRecord::state_at` documents its §2 validation precondition and remains panic-free; step 9 now spells the explicit-None behavior as `valid_until_epoch.or(revoked_at_epoch)`, the lifecycle table states `Some(revoked_at_epoch)` for `valid_until_epoch = None`, and prose/vectors use the earlier-present-bound form. No shipped wire shape or code path changed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 0.3.0   | 2026-12-25 | **Promoted from Draft to Accepted — Ratified v0.3.0.** Four adversarial review rounds and a follow-up verification lens returned PASS with no CRITICAL, HIGH or MEDIUM substantive finding. The acceptance edit deleted the superseded RFC-0854 §7 capability bitmask sentence, replaced the RFC-0854 §8 VK distribution, rotation, revocation and KDF sentences with pointers to this RFC, aligned RFC-0854's error-path vector with RFC-0859 §2.2's `MAX_PROOF_BLOB_SIZE = 16_777_216`, and recorded `VkManifest = 0x0009` in RFC-0852 §3; shipped-status notes now name the implementation. **No VkRecord, VkManifest, vk_root, signing, rotation, revocation, resolution or registry rule changed** — this revision records the status change and the acceptance edit.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 0.4.0   | 2026-12-26 | **Amendment — RFC-0854p-b acceptance edit (§11 of RFC-0854p-b).** Format `0x0002` (multi-key threshold authority) is now accepted alongside format `0x0001` (single-key authority), selected by the provisioned authority kind; §3's struct, field table, preimage and maximum-length bound (`16_781_587` bytes for `0x0001`, `16_782_567` for `0x0002`, and the DGP `VkManifest = 0x0009` payload bound), §5's key derivation and signing/verification rules, §6/§8 version prose and §Forward compatibility are qualified accordingly. The provisioned authority is RFC-0854p-b §2's creator-signed `VkSigningContext` / `ProvisionedVkAuthority` (`resolve_vk_manifest` takes `&ProvisionedVkAuthority`), and §Roles and Authorities, §Design Goals G3, §7's compromised-key recovery (with same-layout threshold/key-change behaviour), §Implicit Assumptions Audit, §Security Considerations, §Adversary Analysis, §10 determinism inputs (resolution-determined fields excluding local `backend`), §8 fork prose, §9 recovery (`VkManifestFetch = 0x000A` by pointer), §12 error variants (`VersionContextMismatch`, `SignerCountMismatch`, `InsufficientSignatures`, `InvalidStwoVerificationKey`, `ChainFetchLimit`) and final refusal paragraph, §Performance Targets, the STWO note in §Test Vectors, §Future Work pointers and the DGP reserved range (`0x000B-0xFFFF`) are updated. §8 step 6 gains RFC-0854p-b §6's STWO structural validation, replaces the STWO bullet in §Security, and §Out-of-scope / §8 carrier comment record `VkManifestFetch = 0x000A`. |

## Related RFCs

- RFC-0854 (Networking): Deterministic Proof Substrate
- RFC-0859 (Networking): Proof-Carrying Envelopes
- RFC-0853 (Networking): Overlay Cryptography
- RFC-0851 (Networking): Gateway Discovery Protocol
- RFC-0852 (Networking): Deterministic Gossip Protocol
- RFC-0126 (Numeric): Deterministic Serialization
- RFC-0127 (Numeric): DCS Blob Amendment
- RFC-0855 (Networking): Mission Overlay Networks

## Related Use Cases

- [Verifiable AI Agents in DeFi](../../../docs/use-cases/verifiable-ai-agents-defi.md)
- [Verifiable Reasoning Traces](../../../docs/use-cases/verifiable-reasoning-traces.md)
- [Probabilistic Verification Markets](../../../docs/use-cases/probabilistic-verification-markets.md)

---

**Version:** 0.4.0
**Submission Date:** 2026-12-24
**Last Updated:** 2026-12-26
**Changes:** Verification-key lifecycle amendment — `VkRecord`/`VkManifest` DCS codecs, `vk_root` Merkle commitment and inclusion proof, HKDF-BLAKE3 VK signing key and manifest signature, non-overlapping epoch rotation, signed non-retroactive revocation, DGP `VkManifest = 0x0009` carrier, ordered resolution into `VerifierRegistry` (`VkError`), and the RFC-0854/RFC-0852 sentences superseded on acceptance. v0.2.0 closes the first adversarial review: fixed format version with epoch-ordered predecessor chain, corrected inclusion-proof algorithm and n=3 vector, revocation/expiry as omitted record states with precedence and mandatory epoch-boundary re-resolution, per-manifest `vk_version`, tag/KDF/authority/RFC-0853-scope corrections, lifecycle diagram, extensibility, anchors, refusal vectors and Key Files. v0.2.1 closes the second review: `expires_at` as the earlier of `valid_until_epoch` and `revoked_at_epoch`, the `ResolvedVk` output and mandatory `last_accepted` advance, and listed-order `VkError` precedence. v0.2.2 propagates the earlier-bound `expires_at` rule to Security/Adversary, makes the `None` handling explicit, bounds the pre-revocation Active sentence by `valid_from_epoch`, defines `ResolvedVk.accepted`, and removes the `unwrap()` from `state_at`. v0.2.3 uses typed `Option::or` for `expires_at`, covers the `revoked_at_epoch == valid_from_epoch` edge and documents the `state_at` precondition. v0.3.0 is the acceptance edit: applied §13 to RFC-0854 §7/§8 and RFC-0852 §3, and updated the shipped-status notes to name the implementation. Implemented by missions 0854p-a1, 0854p-a2 and 0854p-a3. v0.4.0 is the RFC-0854p-b acceptance edit (§11): adds format `0x0002` (multi-key threshold) and `ProvisionedVkAuthority` provisioning, extends `VkError`, adds STWO structural validation at admission, points chain recovery at `VkManifestFetch = 0x000A`, narrows the reserved DGP range to `0x000B-0xFFFF`, and qualifies the determinism, security, performance, adversary and compatibility text.
