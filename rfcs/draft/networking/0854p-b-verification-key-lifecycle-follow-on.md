---
title: "RFC-0854p-b: Verification Key Lifecycle — Provisioning, Chain Fetch, Advertisement, Threshold Signing and Admission Checks"
status: Draft
version: 0.1.0
created: 2026-12-25
updated: 2026-12-25
authors:
  - CipherOcto Core Team
related:
  - RFC-0854p-a (Networking): Verification Key Lifecycle — Merkle Commitment, Rotation and Revocation
  - RFC-0854 (Networking): Deterministic Proof Substrate
  - RFC-0859 (Networking): Proof-Carrying Envelopes
  - RFC-0855 (Networking): Mission Overlay Networks
  - RFC-0853 (Networking): Overlay Cryptography
  - RFC-0851 (Networking): Gateway Discovery Protocol
  - RFC-0852 (Networking): Deterministic Gossip Protocol
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0127 (Numeric): DCS Blob Amendment
---

# RFC-0854p-b: Verification Key Lifecycle — Provisioning, Chain Fetch, Advertisement, Threshold Signing and Admission Checks

## Status

Draft (v0.1.0)

This is a follow-on amendment to RFC-0854p-a, which remains normative for
`VkRecord`, format-`0x0001` `VkManifest`, `vk_root`, the VK signing key,
rotation, revocation and resolution. This draft specifies the items RFC-0854p-a
listed as Future Work F1–F5 and the missing provisioning path for
`vk_signing_public_key`. Every item in this document is **specified and not
shipped**: none of the types, object types or checks below exists in the crate.
On acceptance, the §11 edits are applied to RFC-0854p-a, RFC-0851 and RFC-0852;
this draft does not edit an Accepted RFC's normative text.

## Authors

- Author: @cipherocto

## Maintainers

- Maintainer: @cipherocto

## Summary

RFC-0854p-a proved a `VkManifest` with the mission-derived VK signing key and
resolved it into a `VerifierRegistry`, but left six edges open: the verifier had
no specified way to obtain and authenticate `vk_signing_public_key`; a node that
missed an intermediate manifest could not fetch the predecessor chain; a gateway
could not advertise which key-set roots it held; a single `mission_root_key`
holder was the only VK authority; the STWO verification-key bytes were not
structurally validated at manifest admission; and revocation propagation and
superseded-manifest retention were unstated. This RFC adds a creator-signed
`VkSigningContext` provisioning record, a bounded `VkManifestFetch = 0x000A`
chain-fetch protocol, a `vk_roots_root` field in the GDP `GatewayAdvertisement`,
a k-of-n threshold manifest format `0x0002`, RFC-0859 §5.6.1 structural
validation for STWO records at admission, and epoch-based revocation
propagation and manifest-retention rules.

## Dependencies

**Requires:**

- RFC-0854p-a (Networking): Verification Key Lifecycle — §2–§9 record, manifest, signing, rotation, revocation and resolution rules
- RFC-0854 (Networking): Deterministic Proof Substrate — §7/§8 VK management pointers
- RFC-0859 (Networking): Proof-Carrying Envelopes — §3.1 STWO identifier, §5.6.1 VK encoding, §10 registry
- RFC-0855 (Networking): Mission Overlay Networks — §2.1 mission identity, §2.2 descriptor, §7.1 mission key hierarchy
- RFC-0853 (Networking): Overlay Cryptography — §1.1 HKDF-BLAKE3, §3 identity derivation, §12 non-retroactive revocation
- RFC-0851 (Networking): Gateway Discovery Protocol — §4 advertisement struct and signing, §9 discovery ordering
- RFC-0852 (Networking): Deterministic Gossip Protocol — §3 object types, §5 deduplication, §6 gossip modes
- RFC-0126 (Numeric): Deterministic Serialization — DCS struct and `Option` encoding
- RFC-0127 (Numeric): DCS Blob Amendment — `Blob` and `DVEC` framing

**Optional:**

- RFC-0850 (Networking): Deterministic Overlay Transport — carrier envelopes and `MessageType`

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles)
> 2. All "Requires" RFCs MUST be listed as mission prerequisites
> 3. Optional dependencies MUST be documented separately from required
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted

## Design Goals

| Goal | Target                                                                                                         | Metric                                                                                                                                                                                 |
| ---- | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| G1   | A verifier accepts a `vk_signing_public_key` only from a creator-signed context bound to its mission           | Creator signature, genesis binding and mission-hash recomputation all pass                                                                                                             |
| G2   | A node that missed at most 16 intermediate manifests obtains the complete chain from a responder at the target | Forward chain reaches the successor without an out-of-band manifest; a responder at the target serves any gap up to 17, and a responder ahead by `d` serves gap `g` when `d <= 17 - g` |
| G3   | A multi-key manifest is accepted only with at least `threshold` distinct authorized signatures                 | Fewer than `threshold` valid slots yields `InsufficientSignatures`                                                                                                                     |
| G4   | Any two implementations compute the same `vk_roots_root` for the same accepted manifest set                    | Bit-identical 32-byte root across implementations                                                                                                                                      |
| G5   | A STWO record whose key is not RFC-0859 §5.6.1's structural encoding is refused at manifest admission          | No invalid STWO key enters a resolved registry                                                                                                                                         |
| G6   | Revocation forwarding and manifest retention are bounded and deterministic given the accepted chain            | Retained set is the current manifest plus 16 predecessors; fetch is capped at 16                                                                                                       |

## Motivation

RFC-0854p-a §5 says a verifier receives `vk_signing_public_key` "out of band as
part of its mission context", and its Implicit Assumptions Audit records that no
delivery path exists. A verifier that cannot authenticate that key can be fed a
forged VK authority. RFC-0854p-a §9's recovery semantics say a node that missed
an intermediate manifest "MUST obtain the predecessor first or ask a peer for
the manifest chain", but no request format or response rule is defined. RFC-0854p-a
§8 names no way for discovery to compare key-set roots. A single derived key
means one `mission_root_key` holder can sign every manifest. RFC-0854p-a
§Security Considerations says STWO key bytes are not validated at resolution.
Finally, revocation propagation timing and what a node must retain to answer
chain requests are unstated.

Each gap is closed with a rule that is a deterministic function of signed bytes
and the shared epoch, using only primitives already in the tree (`BLAKE3`,
`HKDF-BLAKE3`, `Ed25519`) and existing RFC-0126/0127 DCS framing.

## Roles and Authorities

### Role/Authority Coverage Table

| Role                 | Identifier                                                             | Authority Scope                                                                   | Lifecycle                                                                                                  | Source/Ref             |
| -------------------- | ---------------------------------------------------------------------- | --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ---------------------- |
| Mission creator      | `creator_public_key` + `VkSigningContext.signature`                    | Issue and replace the mission's `VkSigningContext`; authorize the signing key set | Contexts ordered by `issued_epoch`; a context replaced only by a strictly newer one                        | §2, RFC-0855 §7.1      |
| VK signing authority | `signing_keys` + `threshold`                                           | Sign a `VkManifest` under the provisioned context                                 | Single-key (one key, threshold 1) or multi-key (`1..=16` keys, `1 <= threshold <= n`)                      | §5, RFC-0854p-a §5     |
| Manifest publisher   | Holders of at least `threshold` signing keys                           | Publish manifest bytes to peers                                                   | Stateless; chain-ordered by `previous_vk_root` and `epoch`                                                 | §5, RFC-0854p-a §3, §6 |
| Fetch requester      | Verifying node                                                         | Request a predecessor or current manifest through `VkManifestFetch`               | Bounded by `MAX_CHAIN_FETCH = 16` per acquisition                                                          | §3                     |
| Fetch responder      | DGP gateway with retained manifests                                    | Answer from manifests it holds; never authenticate a manifest                     | Retains the current accepted manifest plus its 16 chain predecessors; serves `M_i` when `c − 16 <= i <= c` | §3, §7                 |
| Advertisement signer | GDP gateway (`GatewayAdvertisement.signature`)                         | Advertise its `vk_roots_root` in a version-2 GADV                                 | Signed per advertisement; sequence strictly monotonic (RFC-0851 §9)                                        | §4                     |
| Verifying node       | Holds `ProvisionedVkAuthority`, `last_accepted` and retained manifests | Validate contexts, fetch chains, resolve manifests and build `VerifierRegistry`   | Context epoch and manifest chain advance monotonically; registry rebuilt per resolution                    | §2, §3, §5, §10        |
| Mission policy owner | `MissionProofPolicy`                                                   | Choose which `proof_system_id` values a mission requires                          | Unchanged from RFC-0859 §8.1                                                                               | RFC-0859 §8.1          |

### Authorities

1. **Provisioning.** A `VkSigningContext` is accepted only when the creator
   signature, the creator identity derivation, the mission-hash recomputation
   and the `issued_epoch` ordering of §2 all pass. The creator is RFC-0855
   §7.1's genesis authority: `mission_genesis_secret` derives from
   `creator_private_key`, and the mission's VK signing authority descends from
   it.
2. **Manifest signing.** The context's `signing_keys` and `threshold` define
   the authority for manifest signatures. A single-key authority signs format
   `0x0001`; a multi-key authority signs format `0x0002` with one slot per
   authorized key (§5). The resolver checks the provisioned authority, not key
   provenance; misprovisioning is listed in the Implicit Assumptions Audit.
3. **Fetch response.** A responder chooses which held manifest to send; it does
   not vouch for it. The requester MUST run §8 resolution on every received
   candidate itself (§3).
4. **Advertisement.** A gateway signs its own `vk_roots_root`; a peer treats a
   comparison as a hint, never as proof of a manifest (§4).
5. **Registry construction.** Unchanged from RFC-0854p-a §Roles and
   Authorities: entries come only from a manifest that passed §8's resolution.

### Role transitions

A `VkSigningContext` has no lifecycle beyond being current or superseded by a
context with a strictly higher `issued_epoch`; an equal epoch is accepted only
as an identical byte-for-byte replay (§2 step 7). Manifest records keep
RFC-0854p-a §9's `NotYetActive` / `Active` / `Expired` / `Revoked` states. A
manifest's lifecycle is current or superseded along the `previous_vk_root`
chain (RFC-0854p-a §6, §8). A node's retention set advances on acceptance and
prunes anything older than the current manifest plus its 16 predecessors (§7).

### Out-of-scope roles

- **Mission creator key rotation and delegation** — RFC-0855 defines no creator
  key rotation; a new creator key changes `mission_hash` and therefore creates
  a different mission identity. Recovery from a compromised creator key is
  outside this RFC (Future Work).
- **Provisioning transport** — the channel that delivers context bytes is not
  specified beyond providing availability; integrity comes from the creator
  signature (§2).
- **DGP negative fetch response** — no message reports that a manifest is
  unavailable; silence is the only response (§3).
- **Proof-time STWO program equality** — RFC-0859 §5.6.1's equality between the
  key's program and a proof's program is a verification-time check owned by
  RFC-0859 and the verifier backend, not manifest admission (§6).

## Specification

### 1. Scope and Relationship to RFC-0854p-a

This amendment extends RFC-0854p-a. Where the two differ, the
difference is recorded in §11 and applied only on acceptance. All multi-byte
integers are big-endian; a DCS struct field is a `u32` field identifier
followed by its value, and an `Option<T>` is `0x00` for `None` or `0x01`
followed by the value for `Some` (RFC-0126, RFC-0127). As in RFC-0854p-a §3,
`mission_id` is 32 raw bytes and names the mission's `MissionId.mission_hash`
of RFC-0855 §2.1; `network_id` is carried separately.

A **single-key authority** is `ProvisionedVkAuthority { signing_keys: [k],
threshold: 1 }`. A **multi-key authority** is any authority with
`threshold > 1` or `signing_keys.len() > 1`. The terms "single-key context" and
"multi-key context" refer to the `VkSigningContext` that produced the authority.

Nothing in §2–§7 is implemented in the crate. RFC-0854p-a's shipped
`dot/pce/vk.rs` has format-`0x0001` only, `resolve_vk_manifest` takes a single
`&[u8; 32]` key, `dgp/object.rs` returns `None` for `0x000A`, and
`gdp/advertisement.rs` has no `vk_roots_root`.

### 2. Provisioning Path (`VkSigningContext`)

The mission creator provisions the VK signing authority as a canonically
encoded **`VkSigningContext`**:

```rust
/// Provisioning record for a mission's VK signing authority (RFC-0854p-b §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkSigningContext {
    /// Context format version; MUST be 0x0001
    pub version: u16,
    /// Network the mission belongs to
    pub network_id: u32,
    /// Mission identifier: MissionId.mission_hash (RFC-0855 §2.1)
    pub mission_id: [u8; 32],
    /// Ed25519 public key of the mission creator
    pub creator_public_key: [u8; 32],
    /// Identity epoch bound into creator_peer_id (RFC-0853 §3)
    pub creator_identity_epoch: u64,
    /// RFC-0853 identity derivation of creator_public_key
    pub creator_peer_id: [u8; 32],
    /// Mission creation epoch (RFC-0855 §2.1)
    pub creation_epoch: u64,
    /// Mission genesis nonce (RFC-0855 §2.1)
    pub genesis_nonce: [u8; 32],
    pub mission_type: u16,
    pub governance_model: u16,
    pub cryptographic_suite: u16,
    pub max_participants: u32,
    pub min_participants: u32,
    pub ttl_epochs: u64,
    pub flags: u64,
    pub retention_policy: u16,
    /// Authorized VK signing public keys, strictly ascending and distinct
    pub signing_keys: Vec<[u8; 32]>,
    /// Minimum valid signatures required from signing_keys
    pub threshold: u16,
    /// Logical epoch at which this context was issued
    pub issued_epoch: u64,
    /// Ed25519 signature by the mission creator over §2's preimage
    pub signature: [u8; 64],
}
```

`VkSigningContext` is a DCS struct with field ids 1–20 in declared order:

| Field ID | Field                    | Encoding                                                                                      |
| -------- | ------------------------ | --------------------------------------------------------------------------------------------- |
| 1        | `version`                | `u16` big-endian; MUST be `0x0001`, else `InvalidContextVersion`                              |
| 2        | `network_id`             | `u32` big-endian                                                                              |
| 3        | `mission_id`             | 32 raw bytes (`MissionId.mission_hash`)                                                       |
| 4        | `creator_public_key`     | 32 raw bytes (Ed25519 public key)                                                             |
| 5        | `creator_identity_epoch` | `u64` big-endian                                                                              |
| 6        | `creator_peer_id`        | 32 raw bytes                                                                                  |
| 7        | `creation_epoch`         | `u64` big-endian                                                                              |
| 8        | `genesis_nonce`          | 32 raw bytes                                                                                  |
| 9        | `mission_type`           | `u16` big-endian                                                                              |
| 10       | `governance_model`       | `u16` big-endian                                                                              |
| 11       | `cryptographic_suite`    | `u16` big-endian                                                                              |
| 12       | `max_participants`       | `u32` big-endian                                                                              |
| 13       | `min_participants`       | `u32` big-endian                                                                              |
| 14       | `ttl_epochs`             | `u64` big-endian                                                                              |
| 15       | `flags`                  | `u64` big-endian                                                                              |
| 16       | `retention_policy`       | `u16` big-endian                                                                              |
| 17       | `signing_keys`           | `DVEC<[u8; 32]>`: `u32_be(count)` then `count` × 32 raw bytes; `1 <= count <= MAX_VK_SIGNERS` |
| 18       | `threshold`              | `u16` big-endian; `1 <= threshold <= signing_keys.len()`                                      |
| 19       | `issued_epoch`           | `u64` big-endian                                                                              |
| 20       | `signature`              | 64 raw bytes                                                                                  |

```rust
pub const VK_SIGNING_CONTEXT_VERSION: u16 = 0x0001;
pub const MAX_VK_SIGNERS: usize = 16;
/// Largest canonical context: 340 + 32 * MAX_VK_SIGNERS = 852 bytes.
pub const MAX_VK_SIGNING_CONTEXT_LEN: usize = 852;
pub const VK_SIGNING_CONTEXT_DOMAIN: &[u8] = b"cipherocto/vk/signing-context/v1";
```

- **Signing preimage.** The creator signs
  `VK_SIGNING_CONTEXT_DOMAIN || dcs_struct(fields 1 through 19, in order)`;
  field 20 is excluded. The tag is 32 bytes, so the preimage is 32 bytes plus
  the unsigned context length of 272 + 32 × `signing_keys.len()` bytes.
- **Length bound.** The unsigned fields are 272 + 32 × n bytes; field 20 adds
  68 bytes. With n = 16 the canonical context is 852 bytes. A decoder MUST
  check field 17's count against `MAX_VK_SIGNERS` (step 1, `TooManySigners`)
  and MUST refuse a remaining input longer than `MAX_VK_SIGNING_CONTEXT_LEN`
  before allocating the key vector.
- **Canonical key order.** `signing_keys` MUST be strictly ascending in
  lexicographic byte order and contain no duplicate, so that slot `i` in a
  format-`0x0002` manifest unambiguously refers to `signing_keys[i]` (§5).
- **Derivation rule by context kind.** A single-key context's `signing_keys[0]`
  MUST equal `Ed25519_public_key(vk_signing_seed(mission_root_key, mission_id))`
  from RFC-0854p-a §5. A verifier holding `mission_root_key` verifies this
  equality at step 6a; one that does not has only the creator signature. A
  multi-key context's keys are independently generated Ed25519 keys authorized
  by the creator; they are not derived from `mission_root_key`, so one holder
  of that root cannot sign for them.

```rust
/// Output of provisioning validation (RFC-0854p-b §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionedVkAuthority {
    pub signing_keys: Vec<[u8; 32]>,
    pub threshold: u16,
}

impl ProvisionedVkAuthority {
    /// True when this authority is the single-key generalization of
    /// RFC-0854p-a §5's provisioned `vk_signing_public_key`.
    pub fn is_single_key(&self) -> bool {
        self.threshold == 1 && self.signing_keys.len() == 1
    }
}
```

**Validation procedure** (`validate_vk_signing_context`). Given the context
bytes, the verifier's `(network_id, mission_id)`, the previously accepted
context bytes `held: Option<&[u8]>`, and the optional
`mission_root_key: Option<&[u8; 32]>`, a node MUST apply these steps in order:

```text
1. Decode the DCS struct in field order with no trailing bytes and
   version == 0x0001. Fields 1-16 have fixed width; at field 17 verify its
   field id and read its u32 count, and if count > MAX_VK_SIGNERS refuse
   TooManySigners before reading any key bytes or checking the total length.
   Otherwise enforce length <= 852 and decode fields 17-20.
   ............... Err(Malformed / InvalidContextVersion / TooManySigners)
2. Compare network_id and mission_id to the caller's mission context
   .............................................................. Err(ContextMissionMismatch)
3. Validate signing_keys and threshold in this order:
   a. len == 0 -> Err(Malformed)
   b. any key value occurs twice -> Err(DuplicateSigner)
   c. any adjacent pair is not strictly ascending (k[i] >= k[i+1]) ->
      Err(UnsortedSigners)  [duplicates were caught in b]
   d. threshold == 0 or threshold > len ->
      Err(InvalidThreshold { threshold, signer_count: len })
   (len > MAX_VK_SIGNERS was refused at step 1 as TooManySigners.)
4. Compute BLAKE3-256(creator_public_key || creator_identity_epoch as u64 BE ||
   "ocrypt:identity:v1") and require it equals creator_peer_id
   ............................................................... Err(InvalidGenesisBinding)
5. Recompute mission_hash = BLAKE3-256(creator_peer_id || creation_epoch as u64 BE ||
   genesis_nonce || mission_type || governance_model || cryptographic_suite ||
   max_participants || min_participants || ttl_epochs || flags || retention_policy)
   with each integer big-endian (RFC-0855 §2.1 as amended by RFC-0985 §C6.3) and
   require it equals mission_id ................................... Err(InvalidGenesisBinding)
6. Verify the creator's Ed25519 signature over the §2 preimage with
   creator_public_key ............................................. Err(InvalidContextSignature)
6a. If the caller supplies mission_root_key AND signing_keys.len() == 1 AND
    threshold == 1: require signing_keys[0] == Ed25519_public_key(
    vk_signing_seed(mission_root_key, mission_id)) .......... Err(MismatchedDerivedSigner)
    (For a multi-key context this derivation check does not apply.)
7. Ordering against held context bytes:
   - held is None: accept any issued_epoch
   - held is Some(h): parse h's issued_epoch; if issued_epoch > h.issued_epoch
     accept; if issued_epoch == h.issued_epoch accept only when the context
     bytes equal h byte-for-byte (idempotent replay); otherwise
     issued_epoch <= h.issued_epoch is Err(ContextEpochNotIncreasing)
8. Return ProvisionedVkAuthority { signing_keys, threshold }; on success the
   caller records the validated context bytes and issued_epoch. A strictly
   higher issued_epoch is a replacement and applies the registry rule below;
   an equal-epoch byte-for-byte replay is a no-op that leaves the held
   authority, last_accepted and VerifierRegistry unchanged
```

Steps 1–7 are refusals in the listed order; failure leaves the held context,
`last_accepted` and `VerifierRegistry` unchanged. Within step 1 the order is:
field 1's `version` (a truncated field 1 is `Malformed`); then fields 1–16 and
field 17's id (`Malformed` on a mismatch); then field 17's count
(`TooManySigners`); then the 852-byte length bound and remaining fields
(`Malformed`). Within step 3 the a–d order is the precedence. Step 8's
authority is what `resolve_vk_manifest` consumes in
place of RFC-0854p-a §8's `vk_signing_public_key: &[u8; 32]`: a single-key
authority with one key and threshold 1 reproduces the old input exactly, so
format-`0x0001` resolution is unchanged.

- **Delivery.** The context bytes are part of the verifier's mission context
  and are delivered before any manifest is resolved. This RFC defines no new
  transport: the bytes carry their own creator signature, so the delivery
  channel provides availability, not integrity. A node MAY accept them from any
  source that passes the procedure above.
- **Replacement and rekeying.** A single-key context changes when
  `mission_root_key` changes under RFC-0855 §7.2; a multi-key context changes
  when the creator issues a new authorized key set or threshold. In both cases
  the creator issues a context with a higher `issued_epoch`. On accepting a
  replacement (step 8, strictly higher `issued_epoch`):
  1. The node installs the new `ProvisionedVkAuthority` and keeps
     `last_accepted` unchanged, because the chain anchor is the accepted
     manifest's `vk_root` and `epoch`, not its signature under the current
     authority.
  2. The node clears its `VerifierRegistry` (or marks it stale so no entry is
     used). It MUST NOT re-resolve the previously accepted manifest under the
     new authority: that manifest was signed by the old authority and would
     fail §8 step 3 (`InvalidSignature`, or `VersionContextMismatch` when the
     replacement changes authority kind).
  3. Proof admission refuses with RFC-0859 §5.2 step 5's `NoVerifierWired` until
     a manifest signed under the new authority and chained from `last_accepted`
     (`previous_vk_root = last_accepted.vk_root`, `epoch > last_accepted.epoch`)
     resolves successfully.
     A context change therefore never resets the manifest chain; it requires the
     new authority to publish a successor manifest. A newly accepted context with
     no successor manifest leaves the mission's proof systems unregistered (a
     fail-closed gap), not accepting proofs under the retired authority's
     registry.
- **Stale-context residual.** A node that has never accepted a context cannot
  detect replay of an older creator-signed context from the record alone; it
  MUST obtain its first context through the mission admission channel and
  persist `issued_epoch` across restarts (§Implicit Assumptions Audit).
- **Test vector.** §Test Vectors gives a single-key context with a creator seed
  of `[0x42; 32]` and a VK signing key derived through
  `HKDF-BLAKE3(salt = "cipherocto/dps/vk/sign/v1", ikm = [0x77; 32], info =
mission_id, length = 32)`.

```rust
/// Provisioning refusal (RFC-0854p-b §10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VkContextError {
    Malformed(String),
    InvalidContextVersion(u16),
    ContextMissionMismatch,
    InvalidGenesisBinding,
    InvalidContextSignature,
    MismatchedDerivedSigner,
    TooManySigners { actual: usize, limit: usize },
    UnsortedSigners,
    DuplicateSigner,
    InvalidThreshold { threshold: u16, signer_count: usize },
    ContextEpochNotIncreasing { held: u64, actual: u64 },
}
```

### 3. Manifest Chain Fetch (F1)

A node that holds `last_accepted` but missed an intermediate manifest refuses the
successor with `PreviousRootMismatch` (RFC-0854p-a §8 step 7). It can now pull
the missing predecessors with a dedicated DGP request object:

```rust
/// DGP object type allocated by RFC-0854p-b §3 (RFC-0852 §3).
pub const GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH: u16 = 0x000A;

/// Request for one VK manifest (RFC-0854p-b §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkManifestFetch {
    /// Fetch format version; MUST be 0x0001
    pub version: u16,
    pub network_id: u32,
    pub mission_id: [u8; 32],
    /// Some(root): a manifest whose vk_root equals root.
    /// None: the responder's current accepted manifest for the mission.
    pub wanted_vk_root: Option<[u8; 32]>,
}
```

`VkManifestFetch` is a DCS struct with field ids 1–4 in order:

| Field ID | Field            | Encoding                                                                    |
| -------- | ---------------- | --------------------------------------------------------------------------- |
| 1        | `version`        | `u16` big-endian; MUST be `0x0001`; any other value is dropped as malformed |
| 2        | `network_id`     | `u32` big-endian                                                            |
| 3        | `mission_id`     | 32 raw bytes                                                                |
| 4        | `wanted_vk_root` | DCS `Option<[u8; 32]>`: `0x00` for `None`, or `0x01` then 32 bytes          |

```rust
pub const VK_MANIFEST_FETCH_VERSION: u16 = 0x0001;
pub const MAX_CHAIN_FETCH: usize = 16;
```

An encoded request is 55 bytes when `wanted_vk_root = None` and 87 bytes when it
is `Some`.

- **Carrier.** The request is a DGP gossip object of type
  `VkManifestFetch = 0x000A` whose payload is the canonical request bytes,
  gossiped in the `MISSION` domain with the request's `mission_id`. On
  acceptance RFC-0852 §3 records `0x000A` and the reserved range becomes
  `0x000B-0xFFFF`. A request SHOULD use `FLAG_DIRECTED`; a relaying gateway MAY
  forward it under its DGP policy. The request carries no authority: a
  responder MUST NOT treat it as authenticated beyond the enclosing
  `GossipObject.signature`, and it MUST NOT be used to select anything except
  a manifest the responder already holds.
- **Response.** There is no response object type: the response is an ordinary
  `VkManifest = 0x0009` object (RFC-0854p-a §8) in the same `MISSION` domain.
  - For `wanted_vk_root = Some(r)`, a responder that retains a manifest whose
    `vk_root` equals `r` MUST send that manifest's canonical bytes.
  - For `wanted_vk_root = None`, a responder that holds an accepted manifest
    for the mission MUST send its current accepted manifest's canonical bytes
    (the one matching its `last_accepted.vk_root`).
  - A responder that holds no matching manifest sends nothing. No negative
    response exists; absence of a reply is neither refusal nor acceptance.
  - A responder MUST send at most one manifest per received request and MUST
    answer only with a manifest it holds (it cannot be induced to fabricate
    one); it SHOULD rate-limit replies to bound response amplification.
  - **Duplicate root.** Because `vk_root` commits to `records` only
    (RFC-0854p-a §4), two canonical manifests can share a `vk_root` while
    differing in `epoch`, `previous_vk_root` or signatures. When a responder
    retains more than one manifest whose `vk_root` equals the requested `r`,
    it MUST send the manifest with the lowest `epoch`; if two retained
    manifests share both `vk_root` and `epoch`, it MUST send the one whose
    canonical bytes are lexicographically lowest. A request names only the
    root, so the requester accepts the returned manifest only if it connects
    to the held chain under §3's round checks. Depending on the alternate
    manifest's `previous_vk_root` and `epoch`, the acquisition may still
    resolve (the manifests share `records`, so they share `vk_root`) or end in
    `PreviousRootMismatch`, `NonMonotonicEpoch` or `ChainFetchLimit`; the
    ambiguity is recorded in the Implicit Assumptions Audit.
- **Verification.** Every received candidate is untrusted. The requester MUST
  verify it through §8 resolution under its `ProvisionedVkAuthority`; the
  responder's identity is not evidence. A candidate is **individually valid**
  when it passes §8 steps 1–6 (including §6's STWO check) under the authority.

**Chain-acquisition procedure** (`acquire_manifest_chain`). Given a target
manifest `T` that is individually valid but fails §8 step 7 with
`PreviousRootMismatch`, and the node's `last_accepted` (`held`):

```text
1. Precondition: T is individually valid.
   - If §8 step 7 failed with NonMonotonicEpoch (held is Some(h),
     T.previous_vk_root == Some(h.vk_root), T.epoch <= h.epoch): refuse
     NonMonotonicEpoch without sending a fetch; a missing predecessor is not
     the cause.
   - Otherwise §8 step 7 failed with PreviousRootMismatch. Let pending = [T];
     cursor = T.previous_vk_root.
     * held is None: cursor is Some(r) (a first manifest with
       previous_vk_root == None would have passed step 7); walk from r.
     * held is Some(h) and cursor is None: the chain does not extend the held
       root; refuse PreviousRootMismatch without sending a fetch.
     * held is Some(h) and cursor is Some(r): r != h.vk_root (else step 7
       would have passed, or failed NonMonotonicEpoch above); walk from r.
2. In each round, for at most MAX_CHAIN_FETCH = 16 rounds:
   a. cursor is Some(r); send VkManifestFetch(version=0x0001,
      network_id=context.network_id, mission_id=context.mission_id,
      wanted_vk_root=Some(r)).
   b. Wait for a candidate over a locally configured bounded window W
      (Class C). The round ends on the first received candidate P that passes
      the checks below, or when W expires with none accepted.
   c. For each received candidate P in arrival order (discard one that does
      not decode to the requested mission or is not individually valid):
      - Require P.vk_root == cursor, else discard and continue waiting.
      - Let oldest = pending[0] (the current oldest collected manifest; the
        successor of P); require P.epoch < oldest.epoch, else discard (forward
        chain epoch must increase).
      - Prepend P to pending; set cursor = P.previous_vk_root.
      - If held is Some(h) and cursor == Some(h.vk_root): chain complete; stop.
      - If cursor is None:
          * held is None -> chain complete (P is the first manifest); stop.
          * held is Some(_) -> the chain does not extend the held root; discard
            the whole pending chain and stop (PreviousRootMismatch).
      - Otherwise the round ends and the next round starts for the new cursor.
   d. If W expires with no accepted candidate, the round consumes one of the
      16 rounds and the next round re-sends for the same cursor.
3. If 16 rounds end without completion (including rounds whose window expired
   with no candidate), refuse with ChainFetchLimit { limit: 16 } without
   running step 4; held, the registry and the retained set are unchanged. The
   window length W is a local Class C timeout: it decides only when a fetch
   round is abandoned, never whether a valid chain is accepted.
4. Resolve pending in ascending epoch order: pending[0] first, then pending[1],
   and so on (each predecessor was prepended, so index 0 is the oldest). The
   first manifest has previous_vk_root equal to the held root (or is the first
   manifest when held is None). Call resolve_vk_manifest once per manifest with
   the current last_accepted. Stop at the first refusal; manifests resolved
   before it remain accepted (state advanced only by successful calls), and T
   MUST NOT be accepted unless every link from the held root to T resolved
   successfully.
```

- **Bound and state.** At most 16 fetch requests and at most 16 predecessor
  manifests are collected in one acquisition; each candidate is at most
  16_782_567 bytes (§5). A node MAY retry a failed acquisition later with a
  fresh 16-round bound; it MUST NOT advance `last_accepted` to `T` on failure.
- **Interaction with ordinary gossip.** A predecessor may also arrive through
  normal `VkManifest` gossip while a fetch is pending; the node treats it as a
  candidate under the same checks. Fetch is the pull path, not a second state
  machine.
- **Determinism.** Request sent, reply chosen and timing are network events
  (Class C); acceptance of a manifest is a function of its verified bytes, the
  authority and `current_epoch` only (Class A).

### 4. `vk_roots_root` in Gateway Advertisement (F2)

RFC-0851 §4's `GatewayAdvertisement` is mission-agnostic, while a manifest
`vk_root` is mission-scoped. A single per-mission `vk_root` field therefore
could not name which mission it commits to. This RFC adds a commitment to the
gateway's accepted manifest-root set:

```rust
struct GatewayAdvertisement {
    version: u16,                  // 0x0002
    gateway_id: [u8; 32],
    network_id: u32,
    sequence: u64,
    logical_timestamp: u64,
    gateway_class: u16,
    capabilities_root: [u8; 32],
    transport_root: [u8; 32],
    route_root: [u8; 32],
    trust_root: [u8; 32],
    vk_roots_root: [u8; 32],       // added by RFC-0854p-b §4
    overlay_endpoints: Vec<OverlayEndpoint>,
    signature: [u8; 64],
}
```

- **Field layout and version.** Under RFC-0126, the fields carry ids 1–13 in
  declaration order; `vk_roots_root` is field 11, `overlay_endpoints` moves to
  12 and `signature` to 13. The advertisement `version` becomes `0x0002`; a
  version-1 advertisement is not accepted after the acceptance edit (a clean
  break per BLUEPRINT §Compatibility). The gateway signature covers fields 1–12
  in order, including `vk_roots_root`; `signature` (field 13) is excluded.
- **Committed set.** The set `S` contains one `(mission_id, vk_root)` pair for
  every mission for which the gateway holds an accepted manifest. Pairs are
  sorted ascending by `mission_id` (lexicographic bytes);
  a `mission_id` appears at most once. The `vk_root` is the one in that
  mission's current accepted manifest (`last_accepted.vk_root`). An empty set is
  valid.
- **Root algorithm.** `vk_roots_root` uses its own domain-separated RFC 6962
  tree, not RFC-0851 §4's untagged and odd-duplicating algorithm:

```text
leaf_hash(mission_id, vk_root) =
    BLAKE3(0x00 || "cipherocto/vk/advert/leaf/v1" || mission_id || vk_root)
internal(left, right) = BLAKE3(0x01 || left || right)
For n > 1, split at k = largest power of two strictly less than n:
    root = internal(MTH(leaves[..k]), MTH(leaves[k..]))
An odd trailing leaf is its own subtree and is never duplicated.
An empty set yields [0x00; 32].
```

- **Use.** A peer compares a gateway's `vk_roots_root` with the root it computes
  over its own accepted manifest set (or with another gateway's root). Equal
  roots mean identical sets; unequal roots mean the sets differ, which is a hint
  and not a fault or a proof about any single manifest (two gateways may serve
  different mission sets). A peer MUST NOT admit a proof or a manifest on the
  strength of an advertisement; manifests are still verified by §8 resolution.
  On a difference, a peer MAY issue `VkManifestFetch` requests with
  `wanted_vk_root = None` for missions it serves, bounded by
  `MAX_CHAIN_FETCH` per acquisition (§3). When a gateway's accepted set changes
  it MUST advertise a new `GatewayAdvertisement` with a higher `sequence`
  (RFC-0851 §9) and the recomputed `vk_roots_root`.

### 5. Threshold VK Signing (F3)

The provisioned `ProvisionedVkAuthority` carries `signing_keys` and
`threshold`. Signing is defined per context kind.

- **Single-key authority.** Manifests use RFC-0854p-a §3 format `0x0001`
  unchanged; field 8 is the single 64-byte `signature` verified against
  `signing_keys[0]` with RFC-0854p-a §5's preimage. No new format is used.
- **Multi-key authority.** Manifests use format `0x0002`. It keeps fields 1–7
  of RFC-0854p-a §3 and replaces field 8 with a fixed-slot signature list:

```rust
/// Threshold manifest, format version 0x0002 (RFC-0854p-b §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VkThresholdManifest {
    pub version: u16,                  // 0x0002
    pub network_id: u32,
    pub mission_id: [u8; 32],
    pub epoch: u64,
    pub records: Vec<VkRecord>,
    pub vk_root: [u8; 32],
    pub previous_vk_root: Option<[u8; 32]>,
    /// One slot per authority key, in signing_keys order
    pub signatures: Vec<Option<[u8; 64]>>,
}
```

| Field ID | Field              | Encoding                                                                                                         |
| -------- | ------------------ | ---------------------------------------------------------------------------------------------------------------- |
| 1        | `version`          | `u16` big-endian; MUST be `0x0002`                                                                               |
| 2        | `network_id`       | `u32` big-endian                                                                                                 |
| 3        | `mission_id`       | 32 raw bytes                                                                                                     |
| 4        | `epoch`            | `u64` big-endian                                                                                                 |
| 5        | `records`          | `DVEC<VkRecord>` exactly as RFC-0854p-a §3 (`1 <= count <= MAX_VK_RECORDS`)                                      |
| 6        | `vk_root`          | 32 raw bytes                                                                                                     |
| 7        | `previous_vk_root` | DCS `Option<[u8; 32]>`                                                                                           |
| 8        | `signatures`       | `DVEC<Option<[u8; 64]>>`: `u32_be(count)` then slots `0x00` or `0x01` + 64 bytes; `1 <= count <= MAX_VK_SIGNERS` |

```rust
pub const VK_THRESHOLD_MANIFEST_VERSION: u16 = 0x0002;
pub const VK_MANIFEST_V2_SIGNING_DOMAIN: &[u8] = b"cipherocto/vk/manifest/v2";
pub const MAX_VK_THRESHOLD_MANIFEST_LEN: usize = 16_782_567;
```

- **Signing preimage (format `0x0002`).** Each signer signs
  `VK_MANIFEST_V2_SIGNING_DOMAIN || dcs_struct(fields 1 through 7, in order)`.
  The 25-byte tag matches the length of RFC-0854p-a §5's `v1` tag, and field 8
  is excluded. Slot `i` is valid for `signing_keys[i]`; a signer fills its own
  slot with `Some(signature)` and leaves the others as `None` (or another
  signer fills them before forwarding). No slot may hold more than one
  signature because each authorized key has exactly one slot.
- **Length bound.** Fields 1–7 occupy 111 bytes with
  `previous_vk_root = None` and 143 bytes with `Some`; field 8 occupies
  4 + 4 + 65 × n bytes (1048 at n = 16); records are at most
  64 × 262_209 = 16_781_376 bytes. The maximum format-`0x0002` manifest is
  therefore `143 + 1048 + 16_781_376 = 16_782_567` bytes; format `0x0001`'s
  maximum remains `16_781_587` bytes. The DGP `VkManifest = 0x0009` payload
  bound is `16_782_567` bytes over both versions.
- **Signature verification at resolution.** RFC-0854p-a §8 step 3 becomes:
  1. Require the manifest version to match the authority:
     `authority.is_single_key()` requires `0x0001`; a multi-key authority
     requires `0x0002`; a known-but-mismatched version is
     `VersionContextMismatch { manifest_version }`.
  2. For `0x0001`, verify the single signature against `signing_keys[0]`;
     failure is `InvalidSignature`.
  3. For `0x0002`, require `signatures.len() == signing_keys.len()`, else
     `SignerCountMismatch { expected, actual }`. For each slot `i` in order:
     `None` contributes nothing; `Some(sig)` MUST verify against
     `signing_keys[i]` on the preimage above, else `InvalidSignature`. Let
     `valid` be the number of verified `Some` slots; require
     `valid >= threshold`, else `InsufficientSignatures { valid, threshold }`.
- **Everything else is unchanged.** `vk_root` is still computed over the
  canonical record bytes of field 5 by RFC-0854p-a §4; record validation,
  ordering, rotation non-overlap, revocation, chain checks, active selection and
  registry construction are those of RFC-0854p-a. `version` remains the format
  version, not a sequence; ordering stays the `previous_vk_root` chain plus a
  strictly increasing `epoch`.
- **Threshold's security premise.** The keys MUST be distinct and independently
  held; §2's strict ordering and uniqueness check enforces distinctness, but
  independent custody is a provisioning obligation (Implicit Assumptions Audit).
  More than `n − threshold` withheld keys leave fewer than `threshold` valid
  signers and prevent a new manifest (liveness), while fewer than `threshold`
  compromised keys cannot produce an accepted manifest (safety).

### 6. STWO VK Structural Validation at Manifest Admission (F4)

RFC-0859 §5.6.1 defines the STWO `verification_key` as a DCS struct of fields
1–3. On admission, every record whose `proof_system_id` is STWO (`0x0001`) MUST
have `verification_key` bytes that pass this structural check:

- decode RFC-0859 §5.6.1's struct (fields 1–3 in order) with no trailing bytes;
- field 1 `version` MUST be `0x0001`;
- field 2 `trace_variant` MUST be `0`, `1` or `2`;
- field 3 `program` MUST be a `DVEC` with `1 <= count <= MAX_STWO_PROGRAM_WORDS`
  and total key length exactly `20 + 32 × count` bytes; each element is the
  32-byte program memory value of eight big-endian `u32` limbs.

```rust
/// Largest program-word count fitting RFC-0854p-a §2's 262_144-byte key bound:
/// 20 + 32 * 8191 = 262_132 <= 262_144; 8192 would be 262_164.
pub const MAX_STWO_PROGRAM_WORDS: usize = 8191;
```

- **Where it runs.** The check extends RFC-0854p-a §8 step 6, after the
  existing per-record validity and non-overlap checks and in canonical record
  order. It covers **every** STWO record in the manifest, including records
  omitted by step 8 as `NotYetActive`, `Expired` or `Revoked`, because the
  encoding is a property of the record, not of its state at `current_epoch`.
- **Failure.** A failing record refuses the whole manifest with
  `VkError::InvalidStwoVerificationKey { vk_version }` (the record's
  `vk_version`). Existing step 6 errors keep precedence; once step 6's other
  checks pass, the STWO check runs in canonical order and the first failing
  record determines the error.
- **What it does not do.** Structural validity does not assert that the key
  verifies any proof, and it does not check RFC-0859 §5.6.1's proof-time
  equality between the program count and `proof...program.len()`; the verifier
  backend still performs that check. Non-STWO proof systems keep their record
  bytes opaque to this RFC.
- **Effect on RFC-0854p-a's manifest test vector.** RFC-0854p-a §Test Vectors
  record 1 uses `verification_key = [0xAA, 0xBB, 0xCC]` for STWO, which does
  not decode as RFC-0859 §5.6.1's struct and fails this check with
  `InvalidStwoVerificationKey { vk_version: 1 }`. That vector remains a codec,
  `vk_root` and signature vector, but its STWO record 1 is not admissible
  under this RFC; the shipped regression test that resolves it successfully
  must either use a conformant key (the §STWO Verification-Key Vector) or
  expect the refusal. §11 records the note.

### 7. Revocation Propagation and Superseded-Manifest Retention (F5)

```rust
/// Chain predecessors retained in addition to the current accepted manifest.
pub const VK_MANIFEST_RETENTION_DEPTH: usize = 16;
pub const VK_REVOCATION_PROPAGATION_SLA_EPOCHS: u64 = 2;
```

**Retention policy.** A node that accepted a manifest chain for a mission MUST
retain the canonical manifest bytes of the current accepted manifest and its
`VK_MANIFEST_RETENTION_DEPTH = 16` chain predecessors (17 manifests in total). It
MAY prune older manifests (and MUST keep total retention bounded) but MUST NOT
prune any of those 17. Retention is per mission and holds exact canonical bytes
so the node can answer §3 requests; at the maximum `0x0002` manifest size the
window is at most 17 × 16_782_567 = 285_303_639 bytes per mission. A node MUST
answer a `VkManifestFetch` for `wanted_vk_root = None` from the current accepted
manifest even when it prunes older ones. Pruning a superseded manifest does not
change record state: state is classified from the current manifest at
`current_epoch` (RFC-0854p-a §8, §9).

**What the retention window serves.** A responder whose current accepted
manifest is `M_c` retains `M_{c−16} … M_c`, so it can answer a request for
`M_i` only when `c − 16 <= i <= c`. For a requester that holds `M_k` and targets
`M_n` with gap `g = n − k`, §3 fetches the predecessors `M_{n−1} … M_{k+1}`,
which is `g − 1` manifests; acquisition therefore completes only for `g <= 17`,
and the oldest needed manifest is `M_{k+1}`. One responder serves the whole
chain iff `n − 1 <= c <= n + 17 − g`: a responder at the target (`c = n`) serves
any gap up to 17, and a responder ahead of the target by `d = c − n >= 0`
serves gap `g` when `d <= 17 − g`. This is the availability condition behind
G2. A node whose oldest needed manifest lies further than 16 predecessors
behind every reachable responder obtains `ChainFetchLimit` from §3.

**Propagation.** A node that accepts a manifest MUST immediately forward its
canonical bytes as a `VkManifest = 0x0009` object in the mission's `MISSION`
domain to its connected peers, and while the manifest is retained it MUST
answer fetch requests for it (§3). This forwarding obligation applies to every
accepted manifest and is the mechanism by which a revocation reaches nodes that
did not see the original publication; it is best-effort (Class C delivery).

**Revocation propagation SLA.** `VK_REVOCATION_PROPAGATION_SLA_EPOCHS = 2` is a
**liveness target**, not a consensus rule: for a node with a live DGP path to a
node that accepted manifest `M`, `M` is expected to arrive within two logical
epochs of `M.epoch`. A node MAY record each accepted manifest's first-receipt
epoch: the delay `first_receipt_epoch.saturating_sub(M.epoch)` (zero when
received in or before the manifest's epoch) is that manifest's measured
propagation delay, and a value greater than 2 is an SLA miss for that
manifest. No deterministic protocol can
guarantee delivery under partition, and a node cannot apply a revocation it has
never received. The
enforceable obligations are therefore the forward-on-accept rule above, the
retention rule, and §3's fetch path; a peer that observes a different
`GatewayAdvertisement.vk_roots_root` (§4) MAY request current manifests for its
missions to close the gap. A node that receives a revocation manifest after
`revoked_at_epoch` still applies RFC-0854p-a §7: records whose revocation is
effective at the shared `current_epoch` are omitted, and proofs accepted before
the revocation epoch are not re-judged. A node MUST NOT infer that a key is
unrevoked because it holds no newer manifest; it also MUST NOT refuse proofs
solely because the two-epoch target elapsed, since the absent manifest is
indistinguishable from a mission with no revocation.

### 8. Determinism Requirements

Every decode, hash, signature verification, context check, threshold count,
STWO structural check and per-manifest resolution step is Class A: given the
same manifest bytes, the same `ProvisionedVkAuthority`, the same held
context/chain state (`last_accepted`) and the same `current_epoch`, two nodes
MUST produce identical results, identical `VerifierRegistry` contents and
identical refusals. Chain-fetch requests, responses, forwarding and
advertisement propagation are Class C network events; the set of manifests a
node holds and the order in which they arrive may differ across nodes. Delivery
order therefore decides which of two competing authority-signed forks is
accepted first: the first accepted manifest becomes `last_accepted`, and a
competing fork whose predecessor is no longer held is refused as
`PreviousRootMismatch`, exactly as in RFC-0854p-a §8. Once a node's held chain
is fixed, every later per-manifest decision is deterministic; the set of
manifests a node holds is not consensus state. No rule in this RFC consults
wall-clock time, local ordering or responder identity. Signing
(`VkSigningContext` by the creator, `VkManifest` by the signing authority) is
Class B and never consensus-ordered.

### 9. RFC-0008 Execution Class Mapping

| Operation                              | Class   | Rationale                                                   |
| -------------------------------------- | ------- | ----------------------------------------------------------- |
| `VkSigningContext` encode / decode     | Class A | Canonical byte encoding                                     |
| Creator context signature verify       | Class A | Consensus-critical authentication                           |
| Creator context signature sign         | Class B | Deterministic but not consensus-ordered                     |
| Mission-hash recomputation             | Class A | Deterministic BLAKE3 over genesis fields                    |
| `VkManifest` `0x0002` decode / encode  | Class A | Canonical byte encoding                                     |
| Threshold signature verification       | Class A | Consensus-critical authentication                           |
| Threshold manifest slot signing        | Class B | Deterministic but not consensus-ordered                     |
| STWO verification-key structural check | Class A | Deterministic byte-shape validation                         |
| Chain-fetch request selection          | Class A | Deterministic given the held root and target                |
| Chain fetch transport and delivery     | Class C | Network timing and responder choice are random              |
| `vk_roots_root` computation            | Class A | Domain-separated BLAKE3 over sorted entries                 |
| Gateway advertisement propagation      | Class C | Transport-dependent                                         |
| Retained window selection              | Class A | Deterministic current + 16 predecessors from accepted chain |
| Revocation forwarding                  | Class C | Network timing and redundancy are random                    |

### 10. Error Handling

RFC-0854p-a §12's `VkError` is extended with the following variants; its
existing variants are unchanged:

```rust
pub enum VkError {
    // RFC-0854p-a §12 variants unchanged ...
    VersionContextMismatch { manifest_version: u16 },
    SignerCountMismatch { expected: usize, actual: usize },
    InsufficientSignatures { valid: usize, threshold: usize },
    InvalidStwoVerificationKey { vk_version: u32 },
    ChainFetchLimit { limit: usize },
}
```

- `VkContextError` (defined in §2) carries provisioning refusals in §2 step
  order. A field-17 count above `MAX_VK_SIGNERS` is refused at step 1 with
  `TooManySigners` before the 852-byte length bound and before any key bytes
  are read. Within step 3 the a–d precedence is: empty `signing_keys` →
  `Malformed`; a duplicate key → `DuplicateSigner`; a non-ascending adjacent
  pair → `UnsortedSigners`; `threshold == 0` or
  `threshold > signing_keys.len()` → `InvalidThreshold`. Step 6a's
  derived-key equality failure is `MismatchedDerivedSigner`.
- `VersionContextMismatch` is returned at resolution step 3 when the manifest's
  format version is valid (`0x0001` or `0x0002`) but does not match the
  authority kind; a version other than these two stays `Malformed` at step 1. A
  format-`0x0002` manifest whose `signatures` slot count is outside
  `1..=MAX_VK_SIGNERS` is also `Malformed` at step 1; a count inside the decode
  bound that differs from the authority's key count is `SignerCountMismatch` at
  step 3.
- `SignerCountMismatch` carries `expected = authority.signing_keys.len()` and
  `actual = manifest.signatures.len()`; an `InvalidSignature` in any `Some` slot
  has precedence over `InsufficientSignatures`, whose `valid` is the count of
  verified `Some` slots and whose `threshold` is `authority.threshold`.
- `ContextEpochNotIncreasing` carries `held = held.issued_epoch` and
  `actual = candidate.issued_epoch`; `InvalidThreshold` carries the candidate's
  `threshold` and `signer_count = signing_keys.len()`.
- `InvalidStwoVerificationKey` is returned at step 6 as specified in §6;
  existing step 6 variants keep precedence.
- `ChainFetchLimit` is returned by §3's acquisition when 16 rounds do not reach
  the held root or the first manifest; it is not a manifest-resolution error and
  leaves the state established before it.
- A malformed or unsupported-version `VkManifestFetch` payload is dropped by a
  responder; no error variant is returned to its sender (the sender is not
  authenticated and no negative response exists).
- Every refusal leaves `last_accepted`, retained manifests, the held context
  and `VerifierRegistry` unchanged, except that §3 step 4 keeps manifests
  already accepted by successful resolutions before a later link fails.

### 11. Superseded and Extended RFC Sentences (Applied on Acceptance)

The following edits are applied on acceptance, following the pattern of
RFC-0854p-a §13's acceptance-edit table. This draft edits none of these
documents itself.

| Document                                                                                                                               | Current sentence (summary)                                                                                                                                                                                                                                                                   | Change applied on acceptance                                                                                                                                                                                                                                                                                                                                                                                                  |
| -------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0854p-a §3                                                                                                                         | "`version` … MUST be `0x0001`; other values are `Malformed`"                                                                                                                                                                                                                                 | Accept `0x0001` and `0x0002` selected by authority kind; `0x0002` is the §5 threshold layout; other versions remain `Malformed`.                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §3 and §8                                                                                                                  | Maximum manifest / DGP payload length is `16_781_587` bytes                                                                                                                                                                                                                                  | `0x0001` remains `16_781_587`; `0x0002` is at most `16_782_567`; the `VkManifest = 0x0009` payload bound is `16_782_567`.                                                                                                                                                                                                                                                                                                     |
| RFC-0854p-a §5 and §8                                                                                                                  | Verifier receives `vk_signing_public_key` out of band; `resolve_vk_manifest` takes `vk_signing_public_key: &[u8; 32]`                                                                                                                                                                        | Replaced by §2's `VkSigningContext` / `ProvisionedVkAuthority`; `resolve_vk_manifest` takes `&ProvisionedVkAuthority` (single-key authority is the exact generalization of the old input).                                                                                                                                                                                                                                    |
| RFC-0854p-a §8 steps 1 and 3                                                                                                           | Step 1 decodes `version == 0x0001`; step 3 verifies the signature under `vk_signing_public_key`                                                                                                                                                                                              | Step 1 decodes `0x0001` or `0x0002` per the version field; step 3 requires version/authority match and applies §5's signature-count and threshold rule.                                                                                                                                                                                                                                                                       |
| RFC-0854p-a §8 step 6                                                                                                                  | Per-system validity, non-overlap and revoked-record bounds                                                                                                                                                                                                                                   | Extended with §6's STWO structural validation for every `proof_system_id = 0x0001` record, refusing with `InvalidStwoVerificationKey`.                                                                                                                                                                                                                                                                                        |
| RFC-0854p-a §9                                                                                                                         | Recovery semantics: a node that missed an intermediate "MUST obtain the predecessor first or ask a peer for the manifest chain"                                                                                                                                                              | Points to §3's `VkManifestFetch = 0x000A` procedure.                                                                                                                                                                                                                                                                                                                                                                          |
| RFC-0854p-a §Implicit Assumptions Audit                                                                                                | "`vk_signing_public_key` is delivered to the verifier through a trusted channel … no shipped delivery path exists"                                                                                                                                                                           | Replaced with §2's creator-signed provisioning context and its verification procedure (still specified-not-shipped until an implementation mission lands).                                                                                                                                                                                                                                                                    |
| RFC-0854p-a §Future Work                                                                                                               | Entries F1–F5                                                                                                                                                                                                                                                                                | Replaced by pointers to §2–§7 of this RFC; remaining open items are this RFC's §Future Work.                                                                                                                                                                                                                                                                                                                                  |
| RFC-0854p-a §Design Goals (G3) and §Roles and Authorities                                                                              | The VK signing key row says "derived from `mission_root_key`"; the Manifest publisher role is "holder of the VK signing private key"; Authorities say "a holder of `mission_root_key` can derive that key … A compromised `mission_root_key` is therefore total authority over VK admission" | State that the signing authority is the creator-provisioned `ProvisionedVkAuthority`: a single-key authority's key is derived from `mission_root_key` as before, while a multi-key authority's keys are independently generated and creator-authorized, so a compromised `mission_root_key` does not grant multi-key signing authority; a multi-key manifest is published by holders of at least `threshold` authorized keys. |
| RFC-0854p-a §5                                                                                                                         | "The VK signing key is derived from the mission root key per RFC-0853 §1.1's HKDF-BLAKE3"; the shipped seed is derived "only by the manifest signer from the provisioned mission root key"                                                                                                   | Scope the derivation to a single-key authority (format `0x0001`); add that a multi-key authority (format `0x0002`) signs with independently generated creator-authorized keys per RFC-0854p-b §2 and §5.                                                                                                                                                                                                                      |
| RFC-0854p-a §7 (Compromised VK signing key)                                                                                            | "recovering from a compromised VK signing key requires rotating the mission root key per RFC-0853 §12 … This RFC defines no separate VK-signing-key successor message"                                                                                                                       | State that single-key recovery rotates the mission root key as before, while multi-key recovery is the creator issuing a replacement `VkSigningContext` with a higher `issued_epoch` and a new authorized key set (RFC-0854p-b §2); a manifest under a superseded context fails §8 step 3 (`InvalidSignature`, or `VersionContextMismatch` on an authority-kind change).                                                      |
| RFC-0854p-a §Implicit Assumptions Audit (derived-authority row) and §Security Considerations                                           | The provisioned `vk_signing_public_key` "is the mission's derived VK authority"; the security bullet says the mission derives it from `mission_root_key` (§5)                                                                                                                                | Reword both to the creator-signed provisioning context: a single-key authority's key equals the derived key and a compromised `mission_root_key` is total authority for it; multi-key keys are independently generated and creator-authorized, and replacement is a new creator-signed context.                                                                                                                               |
| RFC-0854p-a §Adversary Decision Table (manifest signature row)                                                                         | Cost and defense assume "mission-derived VK signing key" and "one Ed25519 signature plus the `mission_root_key` secret"; residual says "recovery via RFC-0853 §12"                                                                                                                           | Qualify the row for the single-key authority; state that a multi-key authority requires `threshold` distinct independent keys, and that recovery for either kind is a creator-signed replacement `VkSigningContext` (RFC-0854p-b §2).                                                                                                                                                                                         |
| RFC-0854p-a §8 fork prose, §Implicit Assumptions Audit (`previous_vk_root` row) and §Adversary Decision Table (`previous_vk_root` row) | "Forking the chain by a holder of the mission root key is possible because the key is the authority"; "a mission-root-key holder can publish two divergent manifests"; "a root-key holder can fork (documented)"                                                                             | Qualify each to the signing authority: for a single-key authority the `mission_root_key` holder; for a multi-key authority a quorum of at least `threshold` authorized keys. Detection and refusal remain the root/epoch comparison of §8 step 7.                                                                                                                                                                             |
| RFC-0854p-a §12                                                                                                                        | `VkError` variants end at `NonMonotonicEpoch`                                                                                                                                                                                                                                                | Add `VersionContextMismatch`, `SignerCountMismatch`, `InsufficientSignatures`, `InvalidStwoVerificationKey` and `ChainFetchLimit` (§10).                                                                                                                                                                                                                                                                                      |
| RFC-0854p-a §Test Vectors                                                                                                              | Manifest vector record 1 uses `verification_key = [0xAA, 0xBB, 0xCC]` for STWO                                                                                                                                                                                                               | Note that the vector is a codec/`vk_root`/signature vector; under §6 its STWO record 1 fails with `InvalidStwoVerificationKey { vk_version: 1 }`. The shipped resolution test that expects success is updated to a conformant STWO key (the §STWO Verification-Key Vector) or expects the refusal.                                                                                                                            |
| RFC-0854p-a §Out-of-scope roles                                                                                                        | "DGP payload-kind allocation" narrows the reserved range to `0x000A-0xFFFF`                                                                                                                                                                                                                  | Narrow the reserved range to `0x000B-0xFFFF` after recording `VkManifestFetch = 0x000A`.                                                                                                                                                                                                                                                                                                                                      |
| RFC-0854p-a §8 carrier comment                                                                                                         | Code comment says `VkManifest = 0x0009` narrows the reserved range to `0x000A-0xFFFF`                                                                                                                                                                                                        | Update the comment to `0x000B-0xFFFF`.                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0854p-a §Performance Targets, §Security Considerations, §Adversary Decision Table                                                  | Manifest size bound stated as `16_781_587` bytes without version qualification                                                                                                                                                                                                               | Qualify every copy as format `0x0001`'s bound; add that format `0x0002` raises the maximum to `16_782_567` bytes (§5).                                                                                                                                                                                                                                                                                                        |
| RFC-0852 §3, §Forward Compatibility                                                                                                    | "`0x000A-0xFFFF`: Reserved for future use" in the enum and "values 0x000A-0xFFFF for future types" in §Forward Compatibility                                                                                                                                                                 | Record `VkManifestFetch = 0x000A`; the reserved range becomes `0x000B-0xFFFF` in §3 and in §Forward Compatibility. Add both a `VkManifest = 0x0009` row and a `VkManifestFetch = 0x000A` row to the Gossipable Payloads table.                                                                                                                                                                                                |
| RFC-0851 §4                                                                                                                            | `GatewayAdvertisement` fields end `trust_root, overlay_endpoints, signature`; test vector uses `version = 1`; "All Merkle roots (`capabilities_root`, `transport_root`, `route_root`, `trust_root`) use the same algorithm"                                                                  | Add `vk_roots_root: [u8; 32]` as field 11 after `trust_root` (shifting `overlay_endpoints` to 12 and `signature` to 13), set `version = 2`, update the test vector, state that the signature covers fields 1–12, and state that `vk_roots_root` is excluded from the list of roots using the RFC-0851 §4 algorithm and follows RFC-0854p-b §4's domain-separated tree.                                                        |
| RFC-0851 §5                                                                                                                            | Capability bitmask unchanged                                                                                                                                                                                                                                                                 | No change; `vk_roots_root` allocates no capability bit.                                                                                                                                                                                                                                                                                                                                                                       |

### Lifecycle Requirements

No new stateful actor type is introduced. A `VkSigningContext` is current or
superseded by a context with a strictly higher `issued_epoch` (§2, Role
transitions); a `VkRecord` keeps RFC-0854p-a §9's `NotYetActive` / `Active` /
`Expired` / `Revoked` states, and a manifest is current or superseded along the
`previous_vk_root` chain (RFC-0854p-a §8). The deterministic state machine is
RFC-0854p-a §9; liveness and time bounds are `MAX_CHAIN_FETCH = 16` rounds (§3)
and `VK_REVOCATION_PROPAGATION_SLA_EPOCHS = 2` as a target (§7). Recovery on a
missed predecessor is §3's fetch; recovery on a replacement context is §2's
registry rule. Fetch responders, advertisement signers and manifest publishers
are stateless with respect to these transitions. No new heartbeat, term or
grace period is defined.

## Performance Targets

| Metric                                          | Target              | Notes                                                                     |
| ----------------------------------------------- | ------------------- | ------------------------------------------------------------------------- |
| `VkSigningContext` decode and validation        | < 5 ms              | Two BLAKE3 digests and one Ed25519 verify                                 |
| STWO structural validation per record           | < 1 ms              | Linear over ≤ 262_144 bytes; ≤ 8_191 words                                |
| Format-`0x0001` manifest signature verification | < 5 ms              | One Ed25519 verify (RFC-0854p-a §Performance Targets)                     |
| Format-`0x0002` manifest verification           | < 80 ms             | Up to 16 slot verifies at < 5 ms each; typically 2–3                      |
| `vk_roots_root` computation                     | O(M log M)          | Sort by `mission_id`, then BLAKE3 over M entries; M = advertised missions |
| Manifest retention window                       | ≤ 285_303_639 bytes | 17 × 16_782_567 worst case per mission (current + 16 predecessors)        |
| Chain acquisition                               | ≤ 16 manifests      | Bounded rounds and bytes per acquisition                                  |

## Implicit Assumptions Audit

| Assumption                                                                                                             | Where Relied Upon          | Blast Radius if False                                                                                                                                                   | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ---------------------------------------------------------------------------------------------------------------------- | -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The mission creator's Ed25519 key is the mission's provisioning authority                                              | §2, §Roles and Authorities | High: a forged creator signature accepts an attacker's signing key set                                                                                                  | Creator signature, identity derivation and mission-hash recomputation all run before the authority is returned (§2 steps 4–6). A compromised creator key is total authority over provisioning; recovery needs a new mission, listed in Future Work.                                                                                                                                                                                    |
| `mission_id` in this RFC and RFC-0854p-a is the 32-byte `MissionId.mission_hash`                                       | §1, §2                     | Medium: a verifier comparing the wrong identifier rejects valid contexts or binds to the wrong mission                                                                  | §2 step 2 compares the context's `mission_id` field to the caller's context; §2 step 5 recomputes it from the genesis preimage.                                                                                                                                                                                                                                                                                                        |
| The provisioning channel provides availability but is not trusted for integrity                                        | §2 delivery                | High if integrity were assumed: a forged context would install a forged VK authority                                                                                    | The context is self-authenticating via the creator signature; the channel is transport only.                                                                                                                                                                                                                                                                                                                                           |
| A verifier with no prior context accepts the first valid creator-signed context                                        | §2 step 7                  | Medium: replay of an older context could reinstall a retired signing key for a fresh node                                                                               | The node obtains its first context through the mission admission channel and persists `issued_epoch` across restarts. Rollback before any context is accepted is an accepted residual.                                                                                                                                                                                                                                                 |
| A single-key context's `signing_keys[0]` equals `vk_signing_public_key(vk_signing_seed(mission_root_key, mission_id))` | §2 derivation rule         | High: a misderived key lets the wrong signer sign manifests                                                                                                             | A verifier holding `mission_root_key` MUST check the equality; one that does not relies on the creator signature. Misprovisioning is a creator-authority failure.                                                                                                                                                                                                                                                                      |
| Multi-key signing keys are independently generated and held                                                            | §5                         | High: keys sharing one seed or host reduce k-of-n to single-key security                                                                                                | The authority set is creator-authorized and keys are distinct (§2 step 3); independent custody is a provisioning obligation, not enforced by bytes.                                                                                                                                                                                                                                                                                    |
| A replacement context's new authority publishes a successor manifest chained from `last_accepted`                      | §2 replacement rule        | Medium: the mission has no registry (`NoVerifierWired`); proofs are refused until a successor manifest resolves                                                         | The node keeps `last_accepted`, clears the registry, refuses proofs as `NoVerifierWired`, and accepts proofs again only after a new-authority manifest chained from `last_accepted` resolves; old manifests are not re-resolved under the new authority.                                                                                                                                                                               |
| `current_epoch` is shared across an admission decision                                                                 | §5, §7                     | High: nodes could classify revoked/active records differently and split verification                                                                                    | RFC-0859 §5.4 and RFC-0854p-a §6 already require a shared epoch; this RFC consumes it without redefining it.                                                                                                                                                                                                                                                                                                                           |
| A responder's current manifest is at, or near, the requester's target                                                  | §3, §7                     | Medium: a lagging responder cannot serve the oldest links; a node farther back falls back to out-of-band                                                                | A responder with current `M_c` retains `M_{c−16} … M_c` and serves a chain `M_k … M_n` (`g = n − k`, fetched `M_{n−1} … M_{k+1}`) iff `n − 1 <= c <= n + 17 − g`. A responder at the target serves any gap up to 17; otherwise the acquisition fails with `ChainFetchLimit` (or `NonMonotonicEpoch` from a duplicate-root alternate) and leaves state unchanged.                                                                       |
| A manifest `vk_root` uniquely names one canonical manifest                                                             | §3, §4, §8                 | Medium: `vk_root` commits to `records` only, so manifests differing in `epoch`, `previous_vk_root` or signatures can share a root; a responder may return the wrong one | A responder sends the manifest with the lowest `epoch`, breaking an equal-epoch tie by lexicographically lowest canonical bytes; the requester validates it against the chain in §3 and ends with `PreviousRootMismatch`, `NonMonotonicEpoch` or `ChainFetchLimit` if it cannot connect. Fork resolution otherwise matches RFC-0854p-a §8: the first accepted chain is held and a competing fork is refused as `PreviousRootMismatch`. |
| `GatewayAdvertisement.vk_roots_root` commits to the gateway's accepted manifest set                                    | §4                         | Medium: a peer could treat a root difference as a fault and issue needless fetch requests                                                                               | Equality/difference is defined over sets; a peer only requests current manifests and always verifies them; a malicious gateway cannot make a node admit a manifest.                                                                                                                                                                                                                                                                    |
| Peers share the same mission set when they compare roots                                                               | §4                         | Low: differing mission sets make the roots differ without either being wrong                                                                                            | The comparison is a hint (§4); no rule refuses a gateway or proof on a root mismatch.                                                                                                                                                                                                                                                                                                                                                  |
| STWO structural validity is sufficient to admit the key's shape, not its cryptographic content                         | §6                         | Medium if misread: a structurally valid but wrong key enters the registry; proof verification then fails or accepts only if backend is broken                           | Admission validates encoding only; RFC-0859 §5.6.1's program equality and backend verification remain mandatory at proof time.                                                                                                                                                                                                                                                                                                         |
| Revocation delivery occurs within the two-epoch SLA for connected nodes                                                | §7                         | Medium: a partitioned node may keep accepting proofs under a revoked key until it receives the manifest                                                                 | The SLA is a Class C liveness target; forward-on-accept, retention and fetch are the enforceable mechanisms. The residual is documented in §Security Considerations.                                                                                                                                                                                                                                                                   |
| Retention and `issued_epoch` survive restarts                                                                          | §2, §7                     | Medium: state loss forces re-provisioning or reduces chain-fetch service depth                                                                                          | The node persists the held context and the retained window; losing them restarts from no context/no chain and requires admission or out-of-band recovery.                                                                                                                                                                                                                                                                              |
| `ProofSystemId` STWO value is `0x0001`                                                                                 | §6                         | Low: the STWO check would apply to the wrong proof system                                                                                                               | RFC-0859 §3.1 allocates STWO as `0x0001`; the check keys on that value.                                                                                                                                                                                                                                                                                                                                                                |

## Security Considerations

- **Forged provisioning.** Accepting a context from an unauthenticated source
  would let an attacker install a signing key that verifies forged manifests.
  §2's procedure checks the creator signature, the RFC-0853 identity binding and
  the RFC-0855 mission hash before returning an authority; failure leaves the
  held context, chain and registry untouched.
- **Stale context replay.** `issued_epoch` ordering rejects older contexts once
  one is held, but a fresh node cannot distinguish an old creator-signed
  context from the latest. Obtain the first context through the mission
  admission channel and persist `issued_epoch`; this residual is accepted and
  recorded in the Implicit Assumptions Audit.
- **Cross-mission and cross-network context replay.** Fields 2 and 3 bind the
  context to `network_id` and `mission_id`; fields 4–16 bind creator identity
  and the genesis preimage (field 5 `creator_identity_epoch` is bound through
  `creator_peer_id` in field 6), and step 5 recomputes `mission_hash` from
  those fields. Replaying a context from another mission or network fails
  `ContextMissionMismatch` or `InvalidGenesisBinding`.
- **Threshold collusion and withholding.** A multi-key authority tolerates up
  to `threshold − 1` compromised keys for safety (fewer than `threshold`
  signatures cannot be forged) and up to `n − threshold` withheld keys for
  liveness (at least `threshold` signers remain); withholding more than
  `n − threshold` keys stops new manifests but cannot make an invalid manifest
  accepted. Any `Some` slot with an invalid signature refuses the manifest
  (`InvalidSignature`) rather than being ignored, so a partially corrupted
  manifest cannot be presented as having enough valid slots; fewer than
  `threshold` valid slots yields `InsufficientSignatures`. The resolver
  verifies each signature only against its indexed key, so a signature cannot
  be replayed into another slot.
- **Chain-fetch amplification and flooding.** Acquisition is capped at 16
  requests and 16 manifests per attempt, each candidate is individually
  verified, and a responder cannot fabricate a valid manifest without the
  signing authority. Unsigned or ill-formed fetch payloads are dropped. A
  responder's lack of trust is explicit in §3.
- **Advertisement spoofing.** A gateway signature protects `vk_roots_root`, and
  the field is only a comparison hint. A forged advertisement cannot cause a
  manifest to be accepted or a proof to be admitted; it can at most trigger
  bounded fetch requests.
- **STWO invalid-key admission.** Structural validation prevents malformed VK
  bytes from entering a resolved registry, but it does not replace the
  backend's proof-time check; a structurally valid key that does not correspond
  to the proof must still be rejected by RFC-0859 §5.6.1/§5.6 verification.
- **Revocation delay and partition.** A node applies a revocation only after it
  holds the manifest that marks `status = 0x01` with `revoked_at_epoch`.
  Forwarding, retention and fetch reduce delay, but during a partition a node
  may accept proofs under a key revoked elsewhere. The non-retroactive rule of
  RFC-0854p-a §7 and RFC-0853 §12 still applies once the manifest arrives.
- **Determinism violations.** None are introduced: every acceptance decision is
  a function of canonical bytes, the provisioned authority and the shared
  `current_epoch`; network timing affects only which manifests are held, never
  the verdict for a given verified chain.
- **Storage exhaustion via retention.** The required retention window is 17
  manifests per mission (current plus 16 predecessors); each manifest is bounded
  at 16_782_567 bytes. A node MUST NOT retain an unbounded chain: additional
  older manifests MAY be kept only within a finite configured bound.

## Adversary Analysis

### Decision Table

| Decision                                                                   | Q1 Beneficiary                                                                | Q2 Cost to Attacker                                                                                     | Q3 Gain if Successful                                        | Q4 Defense (cost to legit op)                                                                                | Q5 Residual Risk                                                                                                  |
| -------------------------------------------------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------- |
| Accept a signing context only with a creator signature and genesis binding | A party impersonating the mission creator seeking arbitrary signing authority | One Ed25519 signature plus the creator private key; forging the mission hash binding                    | Install a VK signing key that verifies forged proofs         | Creator signature, RFC-0853 identity check, mission-hash recomputation before any authority is returned (§2) | Acceptable: a compromised creator key is total authority by design; recovery is a new mission                     |
| Reject a context whose `issued_epoch` does not increase                    | A peer replaying an old creator-signed context to reinstate a retired key     | Possessing an older creator-signed context is free; gaining acceptance for a held-context node is not   | Restore a key the mission replaced                           | Strictly increasing `issued_epoch`; identical bytes only for an equal-epoch replay (§2 step 7)               | Residual: a node with no prior context cannot detect a stale first context (mitigated by admission + persistence) |
| Require `threshold` distinct authorized signatures for format `0x0002`     | A holder of fewer than `threshold` signing keys trying to forge a manifest    | Compromising `threshold` independent signers or their keys                                              | Forge a manifest that installs arbitrary verification keys   | Fixed one-slot-per-key layout, distinct sorted keys, per-slot verify and count ≥ threshold (§5)              | Acceptable: below `threshold` cannot forge; at `threshold` the authority is compromised by definition             |
| Bound chain fetch at 16 manifests and verify each candidate                | A peer flooding fetch replies or a node attempting an unbounded walk          | Valid replies require authority signatures; invalid ones are discarded after decode/verify              | Exhaust memory/CPU on a verifying node                       | 16-round cap, per-manifest size cap, individual validity check, state unchanged on failure (§3)              | Acceptable: work is bounded per acquisition                                                                       |
| Advertise `vk_roots_root` as a signed set commitment                       | A gateway misreporting its held key roots                                     | Creating a valid GADV requires the gateway key; a false root only misleads comparison                   | Cause a peer to trust an unheld root or issue fetch requests | Root is a hint only; manifests are verified by §8 resolution; no proof or manifest is admitted from a GADV   | Acceptable: false advertisements trigger bounded fetch at worst                                                   |
| Validate STWO keys structurally at manifest admission                      | A manifest publisher supplying malformed STWO key bytes                       | A manifest passing signature checks is already authority-signed; malformed key bytes are cheap to craft | Put an unparseable/oversized key in the registry             | RFC-0859 §5.6.1 shape check over every STWO record at step 6, bounded length and count (§6)                  | Acceptable: structural validity is not cryptographic legitimacy; backend verifies proofs                          |
| Retain 16 manifests and forward accepted manifests                         | A lagging node missing a revocation, or a peer withholding one                | Withholding peer does not prevent other connected peers from forwarding                                 | Keep using a revoked key on a lagging node                   | Forward-on-accept, retention depth 16, fetch path; two-epoch SLA is a liveness target                        | Residual: partition or all-peer withholding delays revocation; no deterministic guarantee                         |

## Compatibility

Per `docs/BLUEPRINT.md` (Compatibility) the tree is pre-production: these are
clean breaks, not compatibility windows.

- **No fleet migration.** None of the types, object types or fields exists in
  the tree; nothing is dual-written and no retired-key window is introduced.
- **RFC-0854p-a.** Format `0x0001` remains valid and unchanged for single-key
  authorities; `0x0002` is additive for multi-key authorities. Resolution's
  input becomes `ProvisionedVkAuthority`, with the single-key authority
  reproducing the old `vk_signing_public_key` input exactly. The DGP manifest
  payload bound becomes the larger of the two format maxima.
- **RFC-0851.** On acceptance `GatewayAdvertisement` gains `vk_roots_root` and
  moves to `version = 2`; version-1 advertisements are refused. This follows
  RFC-0851 §9's existing sequence-monotonic advertisement ordering.
- **RFC-0852.** On acceptance `VkManifestFetch = 0x000A` is recorded and the
  reserved range narrows to `0x000B-0xFFFF`; the existing `0x0009` manifest
  carrier is unchanged.
- **Forward compatibility.** `VkSigningContext` version `0x0001`,
  `VkManifestFetch` version `0x0001`, manifest formats `0x0001`/`0x0002` and
  GADV `version = 2` are explicit discriminators. A future field addition bumps
  the relevant version; an unknown version is refused (`Malformed` for manifest
  and fetch payloads, `InvalidContextVersion` for a context), not guessed.

## Test Vectors

### Provisioning Context Vector

A single-key `VkSigningContext` with:

- `version = 0x0001`, `network_id = 1`;
- `creator_public_key` from Ed25519 seed `[0x42; 32]` =
  `2152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db12`;
- `creator_identity_epoch = 0`, so
  `creator_peer_id = BLAKE3-256(creator_public_key || 0u64 BE || "ocrypt:identity:v1")`
  = `c4734ac5bac531c2fca8a248acc36bcedbd6ae0528851b92d84bc4ca196953f6`;
- `creation_epoch = 100`, `genesis_nonce = [0xAB; 32]`,
  `mission_type = 1`, `governance_model = 1`, `cryptographic_suite = 1`,
  `max_participants = 10`, `min_participants = 2`, `ttl_epochs = 0`,
  `flags = 0`, `retention_policy = 1`, giving
  `mission_id = 69d004be406e4d0124de18478a9c596bfb7ae5e359b6b6b4049f1b580cb6d892`;
- `mission_root_key = [0x77; 32]`, so
  `vk_signing_seed = HKDF-BLAKE3(salt = "cipherocto/dps/vk/sign/v1",
ikm = mission_root_key, info = mission_id, length = 32)` =
  `f67900427bee6ee0f0abb7b525ab89acd802a338e138649ae4cb07b26fb4a3e1` and
  `signing_keys = [c488e56e1c7ce5762fe67987713ec75864f0581b5a5d98be217930bac947abc8]`,
  `threshold = 1`;
- `issued_epoch = 7`, signature by the creator seed `[0x42; 32]` over the §2
  preimage.

Computed values (independent Python `blake3` and `cryptography` Ed25519):

| Item                       | Value / Length                                                                                                                     |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Unsigned context DCS bytes | 304 bytes; BLAKE3 `8a5472116b050df9bb6ffcaee9e9b1cfde1d7a3ca0ab70da2056fc6b20080db9`                                               |
| Signing preimage length    | 336 bytes (32-byte tag + 304)                                                                                                      |
| Signing preimage BLAKE3    | `bffba7e341a478df6e1824c145338f1408d874c8493cea05af97eefce686fa23`                                                                 |
| Creator signature          | `f647929d35f268ddf7d14f974fdff8e2999cce482dcfdac957c713dcbfd1437aff2c527c2316d0404311fe064339395e46a1a732527df8a6c7453d80c5a1500f` |
| Full context length        | 372 bytes (304 + field 20: 4-byte id + 64-byte signature)                                                                          |
| Full context BLAKE3        | `c845725f31e96bc3370b6de90f220c527a34cdac7c347a1ca371f0c5a8c2a02f`                                                                 |

The full 372-byte context hex is
`00000001000100000002000000010000000369d004be406e4d0124de18478a9c596bfb7ae5e359b6b6b4049f1b580cb6d892000000042152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db1200000005000000000000000000000006c4734ac5bac531c2fca8a248acc36bcedbd6ae0528851b92d84bc4ca196953f600000007000000000000006400000008abababababababababababababababababababababababababababababababab0000000900010000000a00010000000b00010000000c0000000a0000000d000000020000000e00000000000000000000000f00000000000000000000001000010000001100000001c488e56e1c7ce5762fe67987713ec75864f0581b5a5d98be217930bac947abc800000012000100000013000000000000000700000014f647929d35f268ddf7d14f974fdff8e2999cce482dcfdac957c713dcbfd1437aff2c527c2316d0404311fe064339395e46a1a732527df8a6c7453d80c5a1500f`.

### Threshold Manifest Vector (Format `0x0002`)

Multi-key authority from two independent Ed25519 seeds `[0x99; 32]` and
`[0x88; 32]`, whose public keys sorted ascending are
`332ebe8d27cb7323b3a401c1c13b5dd64bccc0e10ecda1c2b5d11a03779a85e5` and
`b2491d9502ae28630a2bacb2e0c74510ffcdd328c334ff3e1393e75b2d31e7dc`; the
manifest uses two records: record 1 is STWO (`proof_system_id = 0x0001`,
`vk_version = 1`) carrying the §STWO Verification-Key Vector's 52-byte
conformant key, and record 2 is RFC-0854p-a §Test Vectors' RiscZero record.
`vk_root` commits to those two records:
`e69fa4a145083a648fcf04c6a31efa975fb9647aafde1e8bd81aa3a3b0b36c28`, with
`version = 0x0002`, `network_id = 1`, `mission_id = [0x11; 32]`, `epoch = 7`,
`previous_vk_root = None`, `threshold = 2`, both slots `Some`.

Computed values (independent Python `blake3` and `cryptography` Ed25519):

| Item                           | Value / Length                                                                                                                                                                                                                              |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Record 1 DCS bytes             | 109 bytes; hex `00000001000100000002000000010000000300000034000000010001000000020000000000030000000100000000000000010000000200000003000000040000000500000006000000070000000400000000050000000000000000000000060100000000000000640000000700` |
| Record 2 DCS bytes             | 51 bytes; hex `00000001000200000002000000010000000300000002ddee000000040000000005000000000000000000000006000000000700`                                                                                                                      |
| `leaf_hash` record 1           | `cf5b4f122a81ee755e4395fa4f565dd2e79ae42ab225226dc716369e5ab7d869`                                                                                                                                                                          |
| `leaf_hash` record 2           | `e6ad4d3dac2daf6bcffed9a943e60dbf03b2707c436b9f58705aa0d845be1f2e`                                                                                                                                                                          |
| `vk_root`                      | `e69fa4a145083a648fcf04c6a31efa975fb9647aafde1e8bd81aa3a3b0b36c28`                                                                                                                                                                          |
| Unsigned manifest (fields 1–7) | 271 bytes; BLAKE3 `45ec71bf92db99329cd55e1579b034ced31fb24d32d777857ed076d29f775881`                                                                                                                                                        |
| Signing preimage length        | 296 bytes (25-byte `v2` tag + 271)                                                                                                                                                                                                          |
| Signing preimage BLAKE3        | `f78395f24b1047d0ac613b9490fdc83b164af38dcf52a925c1d194b09a930848`                                                                                                                                                                          |
| Slot 0 signature               | `f6e27f7ac9f84fe66097e6af62acd53f10f13a23138b910777b469fd9813c9c2d775c3448e7159ef976ff01182889f5a721a95cd2ed2e6306f2998c751558106`                                                                                                          |
| Slot 1 signature               | `3bcebb7fa9ee4075e6397f278332ad0b59b9ae32f34bdb6ccfcabc10aa75815d8cb43348daa64fd35263821f0d4b361f0e45a9dcc016b87d4a849e4725037505`                                                                                                          |
| Full manifest length           | 409 bytes (271 + field 8: 4-byte id + 4-byte count + 2 × (1 + 64))                                                                                                                                                                          |
| Full manifest BLAKE3           | `d8e1453c313534eec0471fbf01f729974f8e37a3ef6a81dc9b8d2a8230088711`                                                                                                                                                                          |

The full 409-byte manifest hex is
`000000010002000000020000000100000003111111111111111111111111111111111111111111111111111111111111111100000004000000000000000700000005000000020000000100010000000200000001000000030000003400000001000100000002000000000003000000010000000000000001000000020000000300000004000000050000000600000007000000040000000005000000000000000000000006010000000000000064000000070000000001000200000002000000010000000300000002ddee00000004000000000500000000000000000000000600000000070000000006e69fa4a145083a648fcf04c6a31efa975fb9647aafde1e8bd81aa3a3b0b36c280000000700000000080000000201f6e27f7ac9f84fe66097e6af62acd53f10f13a23138b910777b469fd9813c9c2d775c3448e7159ef976ff01182889f5a721a95cd2ed2e6306f2998c751558106013bcebb7fa9ee4075e6397f278332ad0b59b9ae32f34bdb6ccfcabc10aa75815d8cb43348daa64fd35263821f0d4b361f0e45a9dcc016b87d4a849e4725037505`.

### STWO Verification-Key Vector

With `version = 0x0001`, `trace_variant = 0` (Canonical) and a one-word program
whose eight big-endian `u32` limbs are `[0, 1, 2, 3, 4, 5, 6, 7]`:

| Item                    | Value / Length                                                                                                           |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| Program word (32 bytes) | `0000000000000001000000020000000300000004000000050000000600000007`                                                       |
| STWO VK bytes           | 52 bytes; hex `00000001000100000002000000000003000000010000000000000001000000020000000300000004000000050000000600000007` |
| STWO VK BLAKE3          | `27c6ff89291269c2867de3690464c2a148f84ca1570b176183f5d626ea993e74`                                                       |

Boundary checks: `20 + 32 × 8191 = 262_132` bytes is the largest accepted STWO
key with an exact encoding. A count of 8192 with the full encoding
(`20 + 32 × 8192 = 262_164` bytes) exceeds `MAX_VERIFICATION_KEY_SIZE =
262_144` and is therefore refused earlier by RFC-0854p-a §2's key-length bound
as `VerificationKeyTooLarge { actual: 262_164, limit: 262_144 }`; a key that
passes the length bound but whose field-3 count claims 8192 cannot satisfy
`length == 20 + 32 × count` and is refused by §6 as
`InvalidStwoVerificationKey`.

### Fetch Request Vectors

With `version = 0x0001`, `network_id = 1`, `mission_id = [0x11; 32]`:

| Case                                | Encoding / BLAKE3                                                                                                                                                                                                                                                         |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `wanted_vk_root = Some([0x55; 32])` | 87 bytes; hex `000000010001000000020000000100000003111111111111111111111111111111111111111111111111111111111111111100000004015555555555555555555555555555555555555555555555555555555555555555`; BLAKE3 `dd207a2043e89539012e44106d3faf3a57e890bf4bb950f1303b7b3519504542` |
| `wanted_vk_root = None`             | 55 bytes; hex `00000001000100000002000000010000000311111111111111111111111111111111111111111111111111111111111111110000000400`; BLAKE3 `18d346c0c26639fc265f78a33e25c1b2b66c28c38dabb55e5aaf45ff973bd398`                                                                 |

### `vk_roots_root` Vector

Two entries sorted by `mission_id`: `([0x11; 32], [0xAA; 32])` and
`([0x22; 32], [0xBB; 32])`:

| Item            | Value                                                              |
| --------------- | ------------------------------------------------------------------ |
| Leaf 1          | `c5c45698352fa32721e6b3bf20d719b179487263fe9be16d808657f26506d5d7` |
| Leaf 2          | `7ac8c2f0959418487f5bd5b6770ef2e3b6343089ef49776603a420b99c1eda01` |
| `vk_roots_root` | `bac4374268f2a6c5041248ac056e41c6bf7c48a1409a59ec5adac44457d42b35` |
| Empty-set root  | `0000000000000000000000000000000000000000000000000000000000000000` |

### Refusal Vectors

| Case                                                                                                  | Input                                                              | Expected                                                                                                                                                                                 |
| ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Context `version = 0x0002`                                                                            | Any well-formed context bytes with field 1 = 2                     | `InvalidContextVersion(2)`                                                                                                                                                               |
| Context with `creator_peer_id` not the RFC-0853 derivation of `creator_public_key`                    | Valid signature but mismatched binding                             | `InvalidGenesisBinding`                                                                                                                                                                  |
| Context with recomputed `mission_hash` not equal to `mission_id`                                      | One genesis setting changed                                        | `InvalidGenesisBinding`                                                                                                                                                                  |
| Context with a valid creator signature over a different mission's fields                              | `network_id` or `mission_id` differs from the caller's             | `ContextMissionMismatch`                                                                                                                                                                 |
| Context signed by a non-creator key                                                                   | Signature does not verify under `creator_public_key`               | `InvalidContextSignature`                                                                                                                                                                |
| Context with empty `signing_keys`                                                                     | `count = 0`                                                        | `Malformed`                                                                                                                                                                              |
| Context with 17 signing keys                                                                          | `count = 17` in field 17 (checked before the length bound)         | `TooManySigners { actual: 17, limit: 16 }`                                                                                                                                               |
| Context with a duplicate signing key                                                                  | Same key value twice                                               | `DuplicateSigner`                                                                                                                                                                        |
| Context with unsorted distinct signing keys                                                           | `k[0] > k[1]`                                                      | `UnsortedSigners`                                                                                                                                                                        |
| Context with `threshold = 0` or `threshold > signing_keys.len()`                                      | One threshold rule broken                                          | `InvalidThreshold { threshold, signer_count }`                                                                                                                                           |
| Single-key context whose key is not derived from the supplied `mission_root_key`                      | Caller holds `mission_root_key`; `signing_keys[0]` differs         | `MismatchedDerivedSigner`                                                                                                                                                                |
| Replacement context with `issued_epoch` lower than the held context's                                 | `held.issued_epoch = 7`, candidate `issued_epoch = 6`              | `ContextEpochNotIncreasing { held: 7, actual: 6 }`                                                                                                                                       |
| Replacement context accepted with a higher `issued_epoch`                                             | Held authority A, registry R, `last_accepted = M`; new authority B | New authority B installed; registry cleared; `last_accepted` remains `M`; proofs refuse `NoVerifierWired` until a B-signed manifest chained from `M` resolves                            |
| Format-`0x0001` manifest under a multi-key authority, or format-`0x0002` under a single-key authority | Valid signature layout for another kind                            | `VersionContextMismatch { manifest_version }`                                                                                                                                            |
| Format-`0x0002` manifest with a slot count different from `signing_keys.len()`                        | Two signing keys, one slot                                         | `SignerCountMismatch { expected: 2, actual: 1 }`                                                                                                                                         |
| Format-`0x0002` manifest with only one valid slot when `threshold = 2`                                | One `Some` and one `None` slot                                     | `InsufficientSignatures { valid: 1, threshold: 2 }`                                                                                                                                      |
| Format-`0x0002` manifest where a `Some` slot is signed by the key of another slot                     | Slot 0 holds slot 1's signature                                    | `InvalidSignature`                                                                                                                                                                       |
| STWO record with `trace_variant = 3`                                                                  | Struct field 2 = 3                                                 | `InvalidStwoVerificationKey { vk_version }`                                                                                                                                              |
| STWO record with `program` count 0, an in-bound key whose count claims 8192, or trailing bytes        | Struct field 3 breaks the §6 bounds                                | `InvalidStwoVerificationKey { vk_version }`                                                                                                                                              |
| STWO record with the full 262_164-byte encoding for count 8192                                        | Exceeds the key-size bound before §6 runs                          | `VerificationKeyTooLarge { actual: 262_164, limit: 262_144 }`                                                                                                                            |
| Chain acquisition for a target whose `previous_vk_root == held.vk_root` but `epoch <= held.epoch`     | §8 step 7 failed with `NonMonotonicEpoch`                          | `NonMonotonicEpoch`; no fetch sent                                                                                                                                                       |
| Chain acquisition needing more than 16 predecessor manifests                                          | 18-link gap from the held root (17 predecessors)                   | `ChainFetchLimit { limit: 16 }`; state unchanged                                                                                                                                         |
| Fetch reply whose `vk_root` does not equal the requested root                                         | `wanted = Some(A)`, reply has `vk_root = B`                        | Candidate discarded; no state change                                                                                                                                                     |
| Responder retains two manifests sharing the requested `vk_root`                                       | Same `vk_root`, different `epoch`                                  | Responder sends the lowest-`epoch` match (lowest canonical bytes on an equal-epoch tie); the requester applies §3 round checks, so the outcome depends on the alternate manifest's chain |
| Gateway advertisement with `version = 1` after acceptance                                             | Version-1 GADV bytes                                               | Refused as malformed advertisement                                                                                                                                                       |

## Alternatives Considered

| Approach                                                                  | Pros                                                                                        | Cons                                                                                                        |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Creator-signed context with the genesis preimage recomputed               | Self-authenticating from mission identity; no trusted channel needed                        | Larger context (372 bytes at one key, 852 at 16); creator must be online to issue or replace it             |
| Context delivered only out of band with no signature                      | Smallest record                                                                             | No verification path for the verifier; preserves the "trusted channel" assumption RFC-0854p-a left open     |
| Context signed by the VK signing key itself                               | No creator key dependency                                                                   | Circular: the verifier needs the signing public key before it can verify the record that supplies it        |
| Threshold via independent Ed25519 slot signatures (format `0x0002`)       | Uses only existing Ed25519; no new cryptographic primitive; one key per slot is unambiguous | Larger manifest (≤ 16_782_567 bytes); new manifest version and a 16-slot list field                         |
| FROST-Ed25519 threshold signature (single 64-byte signature)              | Keeps format `0x0001`; smaller manifests                                                    | Requires a new threshold signature primitive not in the tree and a signer protocol the tree does not define |
| New DGP object `VkManifestFetch = 0x000A` with existing manifest response | Small request; reuses `VkManifest = 0x0009`; no new response type                           | Adds a DGP object type and requires responder retention                                                     |
| Request over a DOT `MessageType` extension                                | No DGP object allocation                                                                    | RFC-0850 `MessageType` is a closed enum; DGP already carries VK manifests in the `MISSION` domain           |
| Single mission-agnostic `vk_root` scalar in GADV                          | Smallest field                                                                              | Ambiguous: a gateway serves multiple missions and a manifest `vk_root` is per mission                       |
| Per-mission `(mission_id, vk_root)` list in GADV                          | Direct per-mission comparison                                                               | Unbounded advertisement growth without a truncation rule; would add a second VK advertisement structure     |
| STWO validation only at proof-time backend                                | No manifest-admission cost                                                                  | A malformed key propagates into the registry; every proof pays the parse until it fails                     |
| Unbounded manifest retention                                              | Any lagging peer can be served                                                              | Unbounded storage; 17 × 16_782_567 = 285_303_639 is already the largest defensible per-mission window       |
| Hard rejection of proofs after the two-epoch revocation SLA               | Faster revocation pressure                                                                  | Cannot distinguish "no revocation exists" from "revocation not received yet"; would refuse valid missions   |

## Implementation Phases

### Phase 1: Provisioning Context

- [ ] Add `VkSigningContext`, `ProvisionedVkAuthority`, `VkContextError` and the
      §2 decode/validation procedure to `dot/pce`
- [ ] Extend `resolve_vk_manifest` to take `ProvisionedVkAuthority` while keeping
      single-key format-`0x0001` behavior identical
- [ ] Add the §Provisioning Context Vector regression test (372-byte hex,
      signature and BLAKE3 values)

### Phase 2: Threshold Manifest and STWO Admission

- [ ] Add format-`0x0002` `VkThresholdManifest` codec, the `v2` signing
      preimage, slot verification and `VersionContextMismatch` /
      `SignerCountMismatch` / `InsufficientSignatures` refusals
- [ ] Extend RFC-0854p-a §8 step 6 with §6's STWO structural validation and
      `InvalidStwoVerificationKey`
- [ ] Add the threshold manifest, STWO boundary and refusal vector tests
- [ ] Update RFC-0854p-a's shipped manifest-vector regression test (record 1
      key `[0xAA, 0xBB, 0xCC]`) to a conformant STWO key or to expect
      `InvalidStwoVerificationKey`

### Phase 3: Chain Fetch and Retention

- [ ] Add `GossipObjectType::VkManifestFetch = 0x000A` and
      `VkManifestFetch` codec
- [ ] Add `acquire_manifest_chain` with the §3 bound, state rules and
      `ChainFetchLimit`
- [ ] Add the recent-16 retention and forward-on-accept rules (§7)

### Phase 4: Gateway Advertisement

- [ ] Add `vk_roots_root` to `GatewayAdvertisement`, bump the advertisement
      version to 2, and include the field in signing bytes
- [ ] Add `vk_roots_root` computation and the §4 vector test

### Phase 5: Acceptance Edits

- [ ] Apply §11 to RFC-0854p-a, RFC-0851 and RFC-0852 when this RFC is accepted
- [ ] Update architecture pins and ship the implementation missions

## Key Files to Modify

| File                                                             | Change                                                                                                                                                                                               |
| ---------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/octo-network/src/dot/pce/vk.rs`                          | `VkSigningContext`, `ProvisionedVkAuthority`, `VkContextError`, `VkThresholdManifest`, STWO validation, `VkError` extensions, logic per `VkSigningContext` (or a new sibling module `vk_context.rs`) |
| `crates/octo-network/src/dot/pce/mod.rs`                         | Re-export the new types, error variants and constants                                                                                                                                                |
| `crates/octo-network/src/dgp/object.rs`                          | Add `GossipObjectType::VkManifestFetch = 0x000A` and `GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH`                                                                                                          |
| `crates/octo-network/src/gdp/advertisement.rs`                   | Add `vk_roots_root`, version-2 layout and signing bytes including the field                                                                                                                          |
| `crates/octo-network/src/gdp/` (new or existing helper)          | `vk_roots_root` computation over the gateway's sorted accepted manifest set                                                                                                                          |
| `rfcs/accepted/networking/0854p-a-verification-key-lifecycle.md` | §11 acceptance edits (version `0x0001`/`0x0002`, manifest bound, provisioning input, step 3/6, recovery, Future Work)                                                                                |
| `rfcs/accepted/networking/0851-gateway-discovery-protocol.md`    | §11 acceptance edits (`GatewayAdvertisement` field, version 2, test vector, root algorithm exclusion)                                                                                                |
| `rfcs/draft/networking/0852-deterministic-gossip-protocol.md`    | §11 acceptance edits (`VkManifestFetch = 0x000A`, reserved range, payload table row)                                                                                                                 |

## Future Work

- Creator key rotation or delegation of provisioning authority to a mission
  governance body (RFC-0855 defines no creator key rotation today).
- FROST-Ed25519 or another single-signature threshold scheme that preserves a
  single 64-byte signature and removes format `0x0002`'s size growth.
- Per-mission membership proofs against `GatewayAdvertisement.vk_roots_root`,
  if discovery needs to verify one root without comparing whole sets.
- A negative fetch response or availability hint that lets a requester stop
  waiting without polling until its fetch bound is exhausted.
- An epoch-bound manifest heartbeat or freshness proof, so a node could tell a
  quiet mission from a missed revocation without trusting an SLA.

## Rationale

The provisioning record is anchored to the mission creator because RFC-0855
§7.1 already derives the mission's key hierarchy from the creator's key. Making
the context self-authenticating by recomputing `mission_hash` and verifying the
creator's identity binding means a verifier does not have to trust the channel
that carried the bytes, closing the open assumption in RFC-0854p-a without
adding a transport. Threshold signing uses independent Ed25519 slots because
the tree has no threshold signature primitive and this document should not
introduce one; one slot per authorized key is deterministic, reuses the shipped
verification call, and makes slot misuse a direct refusal. The fetch protocol
adds one small request object and reuses the existing manifest object rather
than a new response type, with the same bound (16) that makes retention
serviceable and storage finite. The GADV field is a set root because a gateway
serves many missions; a single per-mission `vk_root` would have no mission to
name. STWO validation at admission stops malformed keys before the registry,
while leaving cryptographic legitimacy to the backend and RFC-0859. The
revocation SLA is stated as a liveness target because no deterministic rule can
guarantee delivery; the enforceable mechanisms are forwarding, retention and
fetch.

## Version History

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-25 | **Initial draft — RFC-0854p-a follow-on amendment.** Adds the creator-signed `VkSigningContext` provisioning path and `ProvisionedVkAuthority` (§2), `VkManifestFetch = 0x000A` bounded chain fetch (§3), `vk_roots_root` in the version-2 GDP `GatewayAdvertisement` (§4), format-`0x0002` k-of-n threshold manifests (§5), RFC-0859 §5.6.1 STWO structural validation at admission (§6), retention/forwarding and the two-epoch revocation SLA target (§7), determinism and execution classes (§8–§9), extended `VkError`/`VkContextError` (§10), the superseded/extended RFC sentence table to apply on acceptance (§11), and independently computed context, threshold-manifest, STWO, fetch, root and refusal vectors. Every item is specified and not shipped; no existing RFC or code path is edited by this draft. |

## Related RFCs

- RFC-0854p-a (Networking): Verification Key Lifecycle
- RFC-0854 (Networking): Deterministic Proof Substrate
- RFC-0859 (Networking): Proof-Carrying Envelopes
- RFC-0855 (Networking): Mission Overlay Networks
- RFC-0853 (Networking): Overlay Cryptography
- RFC-0851 (Networking): Gateway Discovery Protocol
- RFC-0852 (Networking): Deterministic Gossip Protocol
- RFC-0850 (Networking): Deterministic Overlay Transport
- RFC-0126 (Numeric): Deterministic Serialization
- RFC-0127 (Numeric): DCS Blob Amendment

## Related Use Cases

- [Verifiable AI Agents in DeFi](../../../docs/use-cases/verifiable-ai-agents-defi.md)
- [Verifiable Reasoning Traces](../../../docs/use-cases/verifiable-reasoning-traces.md)
- [Probabilistic Verification Markets](../../../docs/use-cases/probabilistic-verification-markets.md)

---

**Version:** 0.1.0
**Submission Date:** 2026-12-25
**Last Updated:** 2026-12-25
**Changes:** Initial draft — provisioning context for `vk_signing_public_key`, bounded manifest chain fetch (`VkManifestFetch = 0x000A`), `vk_roots_root` in the GDP gateway advertisement, threshold manifest format `0x0002`, STWO structural validation at manifest admission, revocation propagation/retention rules, extended error types, and the acceptance-edit table for RFC-0854p-a, RFC-0851 and RFC-0852.
