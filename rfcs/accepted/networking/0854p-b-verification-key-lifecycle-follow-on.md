---
title: "RFC-0854p-b: Verification Key Lifecycle — Provisioning, Chain Fetch, Advertisement, Threshold Signing and Admission Checks"
status: Accepted
version: 0.2.1
created: 2026-12-25
updated: 2026-12-26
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
  - RFC-0850 (Networking): Deterministic Overlay Transport
  - RFC-0126 (Numeric): Deterministic Serialization
  - RFC-0127 (Numeric): DCS Blob Amendment
  - RFC-0985 (Networking): The Configuration Carrier
---

# RFC-0854p-b: Verification Key Lifecycle — Provisioning, Chain Fetch, Advertisement, Threshold Signing and Admission Checks

## Status

Accepted (2026-12-26) — v0.2.1 (2026-12-26) closes the deferred round-14 findings (Ratified v0.2.0)

Promoted from Draft after fourteen adversarial review rounds; the review loop
was stopped by user instruction with the remaining MEDIUM findings recorded in
the round 14 review scratchpad. v0.2.1 fixes those deferred MEDIUM and low
findings without starting a new review round. The acceptance edit applies the §11 sentence
changes to RFC-0854p-a, RFC-0851, RFC-0852 and RFC-0854 and records
`VkManifestFetch = 0x000A`.

This is a follow-on amendment to RFC-0854p-a, which remains normative for
`VkRecord`, format-`0x0001` `VkManifest`, `vk_root`, the VK signing key,
rotation, revocation and resolution. This RFC specifies the items RFC-0854p-a
listed as Future Work F1–F5 and the missing provisioning path for
`vk_signing_public_key`. Phases 1–4 are implemented in `crates/octo-network`
(`dot/pce/vk_context.rs`, `dot/pce/vk.rs`, `dot/pce/vk_fetch.rs`,
`dot/pce/vk_retention.rs`, `dot/pce/vk_acquisition.rs`, `dgp/object.rs`,
`gdp/advertisement.rs`); Phase 5's §11 acceptance edits are applied on
acceptance. The patch-family identifier (`0854p-b`) is retained rather than
renumbered into a standalone 0800–0899 number.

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
- RFC-0853 (Networking): Overlay Cryptography — §1.1 HKDF-BLAKE3, §Test Vectors (Test Vector 1: identity derivation), §12 non-retroactive revocation
- RFC-0851 (Networking): Gateway Discovery Protocol — §4 advertisement struct and signing, §9 discovery ordering
- RFC-0852 (Networking): Deterministic Gossip Protocol — §3 object types, §5 deduplication, §6 gossip modes
- RFC-0126 (Numeric): Deterministic Serialization — DCS struct and `Option` encoding
- RFC-0127 (Numeric): DCS Blob Amendment — `Blob` and `DVEC` framing
- RFC-0985 (Networking): The Configuration Carrier — §C6.3 amendment widening RFC-0855 §2.1's `mission_hash` preimage

**Optional:**

- RFC-0850 (Networking): Deterministic Overlay Transport — carrier envelopes and `MessageType`

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles)
> 2. All "Requires" RFCs MUST be listed as mission prerequisites
> 3. Optional dependencies MUST be documented separately from required
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted

## Design Goals

| Goal | Target                                                                                                         | Metric                                                                                                                                                                                                                                                                                                                                                 |
| ---- | -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| G1   | A verifier accepts a `vk_signing_public_key` only from a creator-signed context bound to its mission           | Creator signature, genesis binding and mission-hash recomputation all pass                                                                                                                                                                                                                                                                             |
| G2   | A node that missed at most 16 intermediate manifests obtains the complete chain from a responder at the target | Forward chain reaches the successor without an out-of-band manifest; a responder at the target that has retained the 17-manifest window serves any gap up to 17, and a responder ahead by `d` that retains the window serves gap `g` when `d <= 17 - g`; a restart-lost or evicted and re-accepted chain serves only manifests it actually still holds |
| G3   | A multi-key manifest is accepted only with at least `threshold` distinct authorized signatures                 | An invalid `Some` slot yields `InvalidSignature`; otherwise fewer than `threshold` verified slots yields `InsufficientSignatures`                                                                                                                                                                                                                      |
| G4   | Any two implementations compute the same `vk_roots_root` for the same accepted manifest set                    | Bit-identical 32-byte root across implementations for the same accepted set on one network                                                                                                                                                                                                                                                             |
| G5   | A STWO record whose key is not RFC-0859 §5.6.1's structural encoding is refused at manifest admission          | No invalid STWO key enters a resolved registry                                                                                                                                                                                                                                                                                                         |
| G6   | Revocation forwarding and manifest retention are bounded and deterministic given the accepted chain            | Required retained window is the current manifest plus up to its 16 existing predecessors (at most 17 manifests, at most 285_303_639 bytes per mission); older manifests MAY be retained only within the configured cap (§7); fetch is capped at 16                                                                                                     |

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

| Role                 | Identifier                                                                                                    | Authority Scope                                                                                                                                                         | Lifecycle                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Source/Ref             |
| -------------------- | ------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------- |
| Mission creator      | `creator_public_key` + `VkSigningContext.signature`                                                           | Issue and replace the mission's `VkSigningContext`; authorize the signing key set                                                                                       | Contexts ordered by `issued_epoch`; a context replaced only by a strictly newer one                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | §2, RFC-0855 §7.1      |
| VK signing authority | `signing_keys` + `threshold`                                                                                  | Sign a `VkManifest` under the provisioned context                                                                                                                       | Single-key (`n = 1` and `threshold = 1`) or multi-key (`2..=16` keys, `1 <= threshold <= n`)                                                                                                                                                                                                                                                                                                                                                                                                                                                             | §5, RFC-0854p-a §5     |
| Manifest publisher   | Holders of at least `threshold` signing keys                                                                  | Publish manifest bytes to peers                                                                                                                                         | Stateless; chain-ordered by `previous_vk_root` and `epoch`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | §5, RFC-0854p-a §3, §6 |
| Fetch requester      | Verifying node serving the mission                                                                            | Request a predecessor or current manifest through `VkManifestFetch`                                                                                                     | Bounded by `MAX_CHAIN_FETCH = 16` rounds, one directly connected peer per request, at most 16 decoded candidates per acquisition for the acquisition's mission from peer links the acquisition sent requests to, and acquisition starts (current-manifest and chain) bounded per served mission and per peer link per local window                                                                                                                                                                                                                       | §3                     |
| Fetch responder      | Any node that serves the mission and accepted a manifest chain (DGP gateway or verifying node)                | Answer from manifests it holds on the requesting peer link only; never authenticate a manifest                                                                          | Retains the current accepted manifest plus up to its 16 existing chain predecessors while it retains the chain (after an eviction, only manifests accepted since); serves `M_i` only when it currently retains `M_i`; for a chain that has retained every acceptance from `M_{max(0, c−16)}` through `M_c` and keeps only the 17-manifest window, the guaranteed minimum is `max(0, c − 16) <= i <= c`; optional older retention may widen it, and a restart-lost, evicted-and-re-accepted or refused-retention chain serves only what it actually holds | §3, §7                 |
| Relaying gateway     | DGP relay (`GossipObject.propagation_flags`)                                                                  | Forward ordinary `VkManifest` gossip under its DGP policy; MUST NOT relay `VkManifestFetch` or a fetch reply                                                            | Stateless; MAY forward ordinary `VkManifest` without verifying (RFC-0854p-a §Roles and Authorities); never relays a fetch                                                                                                                                                                                                                                                                                                                                                                                                                                | §3, RFC-0852 §6        |
| Advertisement signer | GDP gateway (`GatewayAdvertisement.signature`)                                                                | Advertise its `vk_roots_root` in a version-2 GADV                                                                                                                       | Signed per advertisement; sequence strictly monotonic (RFC-0851 §9)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | §4                     |
| Verifying node       | Holds `ProvisionedVkAuthority`, `last_accepted` and retained manifests for its served missions                | Validate contexts, fetch chains, resolve manifests and build `VerifierRegistry`                                                                                         | Context epoch and manifest chain advance monotonically; registry rebuilt per resolution; retains the 17-manifest window, forwards accepted manifests and serves fetch requests on the requesting peer link (§7, §3)                                                                                                                                                                                                                                                                                                                                      | §2, §3, §5, §7, §10    |
| Local operator       | Node-local configuration (served-mission set, served-mission chain retention count, storage cap, rate limits) | Admit missions to the served-mission set; set the maximum number of served mission chains retained, per-node storage cap, per-peer-link reply limit and bounded windows | Local configuration only; affects which chains are retained and served, never a context, manifest or proof-admission verdict                                                                                                                                                                                                                                                                                                                                                                                                                             | §1, §3, §7             |
| Mission policy owner | `MissionProofPolicy`                                                                                          | Choose which `proof_system_id` values a mission requires                                                                                                                | Unchanged from RFC-0859 §8.1                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | RFC-0859 §8.1          |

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
3. **Fetch response.** A responder chooses which held manifest to send, sends
   it only back on the peer link that delivered the request, and applies the
   per-peer reply limit of §3; it does not vouch for it. The requester MUST run
   §8 resolution on every received candidate itself (§3).
4. **Advertisement.** A gateway signs its own `vk_roots_root`; a peer treats a
   comparison as a hint, never as proof of a manifest (§4).
5. **Registry construction.** Unchanged from RFC-0854p-a §Roles and
   Authorities: entries come only from a manifest that passed §8's resolution.
6. **Mission admission and retention limits.** The local operator admits
   missions to the served-mission set and configures the maximum number of
   served mission chains retained, per-node storage cap, per-peer-link reply limit and bounded windows (§1, §3,
   §7). These are local service decisions; they never change a context,
   manifest or proof-admission verdict.

### Role transitions

A `VkSigningContext` has no lifecycle beyond being current or superseded by a
context with a strictly higher `issued_epoch`; an equal epoch is accepted only
as an identical byte-for-byte replay (§2 step 7). Manifest records keep
RFC-0854p-a §9's `NotYetActive` / `Active` / `Expired` / `Revoked` states. A
manifest's lifecycle is current or superseded along the `previous_vk_root`
chain (RFC-0854p-a §6, §8). A node's required retention window advances on acceptance; it prunes manifests
beyond the current manifest plus its 16 predecessors except optional older
manifests it keeps within its configured cap (§7).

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
of RFC-0855 §2.1; `network_id` is carried separately. Because `mission_hash`
does not bind `network_id` (RFC-0855 §2.1), a mission is identified by the
pair `(network_id, mission_id)`: two missions sharing `mission_hash` bytes on
different networks are distinct, and retention, eviction, membership and
selection that name a mission mean that pair.

A **single-key authority** is `ProvisionedVkAuthority { signing_keys: [k],
threshold: 1 }`. A **multi-key authority** is any authority with
`threshold > 1` or `signing_keys.len() > 1`. The terms "single-key context" and
"multi-key context" refer to the `VkSigningContext` that produced the authority.

A node **serves** a mission when that mission is in its locally configured
served-mission set. Provisioning acceptance into the node's state, manifest
resolution that writes `last_accepted` or `VerifierRegistry`, retention,
eviction, the per-node retention bound, membership in the advertisement set of
§4 and chain-fetch acquisition and response (§3) apply only to served missions.
A node MUST NOT write `last_accepted`, `VerifierRegistry`, retained bytes or
`vk_roots_root` for a non-served mission, MUST NOT run chain acquisition for
one, and MUST NOT let a non-served mission occupy a retention slot or enter
eviction. A node MAY statelessly verify a context or manifest for a non-served
mission without persisting any of that state.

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
    /// Identity epoch bound into creator_peer_id (RFC-0853 §Test Vectors, Test Vector 1)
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
  and MUST refuse an input whose total length exceeds
  `MAX_VK_SIGNING_CONTEXT_LEN` (852 bytes) before allocating the key vector.
- **Canonical key order.** `signing_keys` MUST be strictly ascending in
  lexicographic byte order and contain no duplicate, so that slot `i` in a
  format-`0x0002` manifest unambiguously refers to `signing_keys[i]` (§5).
- **Derivation rule by context kind.** A single-key context's `signing_keys[0]`
  MUST equal `Ed25519_public_key(vk_signing_seed(mission_root_key, mission_id))`
  from RFC-0854p-a §5. This is an issuance requirement on the mission creator:
  no acceptance step consumes `mission_root_key`, because the caller's stored
  root may be superseded after an RFC-0855 §7.2 rotation or the node may be a
  fresh node with a stale local root. A verifier holding a `mission_root_key`
  MAY compare the two locally and report a mismatch, but a mismatch MUST NOT
  refuse a context that passes the procedure below; the creator signature in
  step 6 is the acceptance authority. A multi-key context's keys are
  independently generated Ed25519 keys authorized by the creator; they are not
  derived from `mission_root_key`, so one holder of that root cannot sign for
  them.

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
format-`0x0001` resolution's signature step is unchanged; §6's STWO structural
validation still extends step 6 for every STWO record in both formats.

- **Delivery.** The context bytes are part of the verifier's mission context
  and are delivered before any manifest is resolved. This RFC defines no new
  transport: the bytes carry their own creator signature, so the delivery
  channel provides availability, not integrity. A node accepts a context into
  its state only for a mission in its served-mission set and MAY accept the
  bytes from any source that passes the procedure above; the source is not an
  acceptance input, so a fresh node SHOULD obtain its first context through
  the mission admission channel to limit stale-context replay exposure while
  acceptance of a context itself remains a function of the candidate context
  bytes, the caller's mission context and the held context bytes (§8).
  A context for a non-served mission is at most a stateless check (§1, §7).
  Manifest resolution that updates `last_accepted` or `VerifierRegistry` is
  likewise limited to served missions (§1).
- **Replacement and rekeying.** A single-key context changes when
  `mission_root_key` changes under RFC-0855 §7.2; a multi-key context changes
  when the creator issues a new authorized key set or threshold. In both cases
  the creator issues a context with a higher `issued_epoch`. On accepting a
  replacement (step 8, strictly higher `issued_epoch`):
  1. The node installs the new `ProvisionedVkAuthority` and keeps
     `last_accepted` unchanged, because the chain anchor is the accepted
     manifest's `vk_root` and `epoch`, not its signature under the current
     authority.
  2. The node clears its `VerifierRegistry`: the registry MUST become empty
     (not merely marked stale) so two nodes accepting the same replacement hold
     identical registry contents (§8). It MUST NOT re-resolve the previously
     accepted manifest under the new authority: the chain anchor
     `last_accepted`, not a proof under the current authority, is what a
     successor extends.
  3. Proof admission refuses with RFC-0859 §5.2 step 5's `NoVerifierWired` until
     a manifest accepted under the new authority resolves successfully: when
     `last_accepted` is `Some`, it must be chained from `last_accepted`
     (`previous_vk_root = last_accepted.vk_root`,
     `epoch > last_accepted.epoch`); when `last_accepted` is `None`, any
     manifest accepted under the new authority with `previous_vk_root = None`
     qualifies.
     A context change therefore never resets the manifest chain; it requires the
     new authority to publish a successor manifest. A newly accepted context with
     no successor manifest leaves the mission's proof systems unregistered (a
     fail-closed gap), not accepting proofs under the retired authority's
     registry. A node whose `last_accepted` is on a competing fork (two
     validly signed chains) needs a successor chained from its own accepted
     root; a successor chained from another fork is refused as
     `PreviousRootMismatch` (RFC-0854p-a §8), so nodes on different forks
     remain partitioned permanently unless an out-of-band state reset discards
     `last_accepted`. A connecting chain cannot bridge distinct `vk_root`s: a
     manifest has a single `previous_vk_root`, and step 7 always compares it
     against the then-current `last_accepted.vk_root` rather than re-anchoring
     `last_accepted`.
- **Superseded-context residual.** A manifest's signature preimage does not
  bind the `VkSigningContext` or its `issued_epoch`; the context epoch alone
  retires no key. A replacement retains or changes the key layout and the
  threshold:
  - If the replacement keeps the same key layout (the same authorized keys at
    the same slot positions, including the same single key) and the same
    `threshold`, a correctly chained manifest signed under the superseded
    context still verifies under the new authority at §8 step 3; its acceptance
    then turns only on the remaining §8 checks, the §6/step 6 STWO structural
    check and the chain position at step 7 (`previous_vk_root` is not
    `last_accepted.vk_root` or its `epoch` is not greater).
  - If the replacement keeps the same keys and slot positions but raises
    `threshold`, a correctly chained manifest whose valid slot count is below
    the new `threshold` is refused `InsufficientSignatures { valid, threshold }`
    at §8 step 3; one whose valid slot count meets the new `threshold` still
    verifies. Lowering `threshold` likewise accepts a same-layout manifest
    whose valid slot count meets the new `threshold`.
  - If the replacement changes the key count, a slot's key value or the slot
    positions, format `0x0001` under a multi-key authority or `0x0002` under a
    single-key authority is `VersionContextMismatch`; when the authority kind and
    required format are unchanged, a changed slot count is
    `SignerCountMismatch`. Under a single-key authority a replacement that
    changes `signing_keys[0]` keeps format `0x0001` required, so an old-key
    format-`0x0001` manifest fails as `InvalidSignature` at §8 step 3 (a
    format-`0x0001` manifest has no `Some` slot). For format `0x0002`, a `Some`
    slot whose key was removed, replaced or moved to another index fails as
    `InvalidSignature`; a `None` slot and a `Some` slot signed by a key still
    at the same index keep verifying, so a format-`0x0002` manifest is refused
    when a `Some` slot fails or the valid count is below `threshold`. A
    new-layout manifest signed by retained keys verifies once its slots pass
    §8 step 3.
    A replacement meant to retire an old key MUST remove it from
    `signing_keys`: only removal denies that key's signature in accepted
    manifests. Raising `threshold` above the number of retained compromised keys
    makes those keys alone insufficient to reach `threshold`, but a retained
    key's `Some` slot still verifies and counts toward `valid` on any correctly
    chained manifest whose other signers fill the remaining slots; a `threshold`
    raise refuses only manifests whose valid slot count is below the new
    threshold, and the context epoch alone refuses none.
- **Stale-context residual.** A node that has never accepted a context cannot
  detect replay of an older creator-signed context from the record alone; as a
  local provisioning measure it SHOULD obtain its first context through the
  mission admission channel and MUST persist the held context bytes, including
  `issued_epoch`, across restarts; `held` is those bytes, and a persisted epoch
  alone cannot supply the held context. The arrival source is not an acceptance
  input (§8), so replay before any context is accepted remains an accepted
  residual (§Implicit Assumptions Audit). A node
  holding epoch `k` likewise cannot distinguish a creator-signed intermediate
  context `j` (`k < j < latest`) from the latest until the latest arrives; `j`
  is accepted under step 7 and remains current until a higher-`issued_epoch`
  context is accepted, so the creator retires a key only in the highest context
  it publishes and every node must accept that context to apply the
  retirement.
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
  carried in the `MISSION` domain with the request's `mission_id`. It is **not
  gossiped**: the requester sends it to exactly one directly connected peer over
  the existing DGP peer link, with `FLAG_DIRECTED` and `ttl_hops = 1`. A
  valid received request has `ttl_hops == 1`; a receiving node MUST process it,
  treat `ttl_hops` as 0, and MUST NOT relay it. A node that receives a copy from
  more than one neighbour or with any other `ttl_hops` value (including 0 or a
  value above 1) drops it as malformed. On
  acceptance RFC-0852 §3 records `0x000A` and the reserved range becomes
  `0x000B-0xFFFF`. Each request is a new `GossipObject` with its own `logical_timestamp` and
  signature, so RFC-0852 §5's identical-`object_hash` deduplication does not
  discard a re-send in a later round. The request carries no authority and its
  `origin_gateway` field is advisory only: a responder MUST NOT treat the request as
  authenticated beyond the enclosing `GossipObject.signature`, MUST key any
  reply limit or destination on the receiving peer link rather than on the
  payload's `origin_gateway`, and MUST NOT use the request to select anything
  except a manifest the responder already holds.
- **Response.** There is no response object type: the response is an ordinary
  `VkManifest = 0x0009` object (RFC-0854p-a §8) in the same `MISSION` domain.
  - For `wanted_vk_root = Some(r)`, a responder that retains a manifest for the
    request's `(network_id, mission_id)` whose `vk_root` equals `r` MUST send
    that manifest's canonical bytes, subject to the duplicate-root selection
    below. Manifests retained for another mission or network are never
    candidates, even when their `vk_root` equals `r`.
  - For `wanted_vk_root = None`, a responder that retains the mission's
    current accepted manifest MUST send that manifest's canonical bytes (the
    one matching both its `last_accepted.vk_root` and its
    `last_accepted.epoch`, i.e. the current accepted canonical bytes). The
    lowest-epoch duplicate-root tie-break applies only to `Some(r)` requests;
    a `None` request names the current accepted manifest.
  - A responder that retains no matching manifest (including one whose chain
    was evicted under §7) sends nothing. No negative response exists; absence
    of a reply is neither refusal nor acceptance.
  - A responder MUST send at most one manifest per received request and MUST
    answer only with a manifest it retains (it cannot be induced to fabricate
    one). It MUST send the reply as a `VkManifest = 0x0009` object on the same
    peer link from which the request was received, with `FLAG_DIRECTED` and
    `ttl_hops = 1`, MUST NOT gossip it to any other peer, and MUST NOT address it
    by the request's `origin_gateway` field when that field differs from the
    receiving link's peer. Only the directly connected peer that received the
    request can reply, so a request reaches one responder and never fans out.
    The responder MUST enforce a local per-peer-link reply limit: a configured
    maximum (at least 1) number of manifest replies to one peer link per local
    non-zero rate window, with requests above the limit dropped without a reply. Malformed or
    unsupported-version requests are likewise dropped without a reply (§10). A
    request above the limit or malformed is not answered even for a retained
    chain; §7's answer obligation applies to a well-formed in-budget request. A
    reply accepted by the requester is then forwarded normally under §7.
  - **Duplicate root.** Because `vk_root` commits to `records` only
    (RFC-0854p-a §4), two canonical manifests (for the same mission or different
    missions) can share a `vk_root` while differing in `version`, `network_id`,
    `mission_id`, `epoch`, `previous_vk_root` or signatures; within one mission
    the differing fields are `version`, `epoch`, `previous_vk_root` and
    signatures. When a responder retains more
    than one manifest for the request's `(network_id, mission_id)` whose
    `vk_root` equals the requested `r`, it selects only among those manifests:
    if it serves the request's mission and holds its provisioned authority
    (§2) and at least one such manifest is in the format that authority
    requires, it narrows to those manifests; otherwise (including the case
    where the narrowing would leave no manifest, for example after a
    context replacement changed the required format) it selects over all of
    them. It MUST send the selected manifest with the lowest `epoch`; if two
    selected manifests share both `vk_root`
    and `epoch`, it MUST send the one whose canonical bytes are
    lexicographically lowest. A request names the mission, network and a
    manifest root, not a manifest epoch or identity and no format, so the
    requester accepts the returned manifest only if it connects to the held
    chain under §3's round checks; a candidate whose format does
    not match the requester's authority is refused at §8 step 3
    (`VersionContextMismatch`) and counted against the candidate budget. Depending on the alternate
    manifest's `previous_vk_root` and `epoch`, the acquisition may still
    resolve (the manifests share `records`, so they share `vk_root`) or end in
    `PreviousRootMismatch`, `NonMonotonicEpoch` or `ChainFetchLimit`. If two
    individually valid same-root candidates arrive on a request-sent link,
    arrival order decides which is processed first (Class C, §8); one may
    connect the chain and the other ends with `PreviousRootMismatch`. The
    ambiguity is recorded in the Implicit Assumptions Audit.
- **Verification.** Every received candidate is untrusted. The requester MUST
  verify it through §8 resolution under its `ProvisionedVkAuthority`; the
  responder's identity is not evidence. A candidate is **individually valid**
  when it passes §8 steps 1–6 (including §6's STWO check) under the authority.

**Current-manifest acquisition (`wanted_vk_root = None`).** A node that
serves a mission MAY send `VkManifestFetch(wanted_vk_root = None)` to obtain
the responder's current accepted manifest. One current-manifest acquisition is
one bounded attempt for one served mission: it starts when the node sends a
`None` request (for example after an advertisement root difference, §4) and
ends when its reply has been resolved at §8 — accepted, or refused (a refused
reply is not retried by this acquisition; an individually valid reply failing
step 7 starts a separate chain acquisition below) — when the node abandons the
attempt with no further `None` request left to send, or when its 16-request or
16-candidate budget is spent, whichever comes first. `W_none` is a local bounded window
(Class C) for a reply to one `None` request: when `W_none` expires, the
unanswered request ceases to be outstanding and the node MAY send its next
`None` request within the acquisition's 16-request budget or abandon the
acquisition; a silent responder therefore never permanently blocks a later
acquisition. The node MUST send each such request to one directly connected
peer link that has remaining per-peer-link start capacity for the current
window (or was already counted for this acquisition), counting the start
against that link at send time, under the same carrier rules above, MUST keep
at most one outstanding `None` request per mission, MUST send at most
`MAX_CHAIN_FETCH = 16` `None` requests per acquisition, and MUST decode at most
16 received candidates per acquisition. A received `VkManifest` object is a candidate of the acquisition when its
enclosing `GossipObject.domain_id` is the `MISSION` domain for this
acquisition's `(network_id, mission_id)` — scope `MISSION` and the same
`network_id` and `mission_id`, readable without decoding the manifest payload —
and it was received on a peer link to which this acquisition sent a `None`
request. A manifest whose `domain_id` names another mission or scope, on any
link including a request-sent one, and a manifest received on any other link
are handled as ordinary manifests under §8 and do not count against the
acquisition's candidate budget. A candidate whose payload fails to decode or
names a different `(network_id, mission_id)` than its `domain_id` is counted
against the 16-candidate budget and decoded like any other candidate, then
discarded. Each reply is an untrusted
candidate verified individually through §8 under the node's
`ProvisionedVkAuthority`. A reply accepted at §8 is handled like any accepted
manifest; when it is individually valid but fails §8 step 7 with
`PreviousRootMismatch` or `NonMonotonicEpoch`, `acquire_manifest_chain` runs
from that manifest as a separate acquisition with its own 16-round, 16-request
and 16-candidate budget (the two budgets are not shared).

**Acquisition start bounds.** A node MUST bound how often it starts an
acquisition — a current-manifest (`wanted_vk_root = None`) acquisition or a
chain acquisition (`acquire_manifest_chain`) — per served mission and per
responder peer link within a locally configured bounded window (Class C; the window is non-zero
and every configured bound is at least 1): at most one current-manifest start
and a configured number of chain-acquisition starts per served mission per
window, and at most a configured number of starts of either kind against one
peer link per window. A chain acquisition counts
one start against every peer link to which it sends a request, and a
current-manifest acquisition counts one start against every peer link to which
it sends a `None` request; repeated requests to the same link within one
acquisition count once against that link. A repeated, replayed or
oscillating `GatewayAdvertisement` (§4), a repeated root difference, or a
repeated individually valid manifest that fails §8 step 7 MUST NOT start a new
acquisition while either the relevant per-mission bound or the per-peer-link
bound of a link it would use is exhausted for the window; a higher gateway
`sequence` does not lift the bound. Starting an acquisition requires remaining
capacity in both the relevant per-mission bound and the per-peer-link bound of
every link to which it sends a request: exhaustion of either bound blocks a
start to that link, and the node MUST NOT start another acquisition against it
until the window has elapsed; remaining capacity in both bounds permits another
start within the same window. These start bounds decide only
when an acquisition may start, never whether any manifest is accepted, and are
not shared with an acquisition's own 16-round bound.

**Chain-acquisition procedure** (`acquire_manifest_chain`). Given a target
manifest `T` that is individually valid but fails §8 step 7 (with
`PreviousRootMismatch` or `NonMonotonicEpoch`), and the node's `last_accepted`
(`held`), which in steps 2c and 4 denotes the then-current `last_accepted`
(ordinary-gossip processing during a wait may advance it); step 1 checks the
state with which the acquisition starts. The mission MUST be in the node's
served-mission set (§1); a node
MUST NOT run acquisition for a non-served mission (it may statelessly verify
`T`):

```text
1. Precondition: T is individually valid.
   - If §8 step 7 failed with NonMonotonicEpoch (held is Some(h),
     T.previous_vk_root == Some(h.vk_root), T.epoch <= h.epoch): refuse
     NonMonotonicEpoch without sending a fetch; a missing predecessor is not
     the cause.
   - Otherwise §8 step 7 failed with PreviousRootMismatch. If held is
     Some(h) and T.epoch <= h.epoch, no chain reaching h can end at a target
     with an epoch at or below h.epoch: refuse PreviousRootMismatch without
     sending a fetch. Also refuse PreviousRootMismatch without sending a fetch
     when no integer epoch exists for a predecessor: held is None and
     T.epoch == 0, or held is Some(h) and T.epoch <= h.epoch + 1 (checked
     without overflow). Otherwise let pending = [T]; cursor =
     T.previous_vk_root.
     * held is None: cursor is Some(r) (a first manifest with
       previous_vk_root == None would have passed step 7); walk from r.
     * held is Some(h) and cursor is None: the chain does not extend the held
       root; refuse PreviousRootMismatch without sending a fetch.
     * held is Some(h) and cursor is Some(r): r != h.vk_root (else step 7
       would have passed, or failed NonMonotonicEpoch above); walk from r.
2. In each round, for at most MAX_CHAIN_FETCH = 16 rounds:
   a. cursor is Some(r); choose one directly connected peer whose link has
      remaining per-peer-link start capacity for the current window (or was
      already counted for this acquisition), count the start against that
      link at send time, and send it
      VkManifestFetch(version=0x0001, network_id=context.network_id,
      mission_id=context.mission_id, wanted_vk_root=Some(r)) on that peer
      link with FLAG_DIRECTED and ttl_hops = 1. A link with no remaining
      per-peer-link start capacity is not selected; a round with no such peer
      sends no request. Another round MAY choose a different peer.
   b. Wait for a candidate over a locally configured bounded window W
      (Class C). The round ends on the first received candidate P that passes
      the checks below, or when W expires with none accepted. Only a manifest
      whose enclosing GossipObject.domain_id is the MISSION domain for this
      acquisition's (network_id, mission_id) and that was received on a peer
      link to which this acquisition sent a request is a candidate of this
      acquisition; only such manifests count against the acquisition's
      candidate budget and are decoded for it. Across the whole acquisition the requester decodes
      and verifies at most MAX_CHAIN_FETCH = 16 such candidates; any further
      manifest for this mission on a request-sent link is dropped without
      decoding. A manifest for another mission (on any link), and a manifest
      received on any other link, is handled as an ordinary manifest under §8
      and neither counts against nor advances this acquisition.
   c. For each received candidate P in arrival order (P is already counted
      against the candidate budget and decoded; discard one whose payload does
      not decode, whose payload network_id/mission_id does not match the
      requested mission, or that is not individually valid):
      - Require P.vk_root == cursor, else discard and continue waiting.
      - Let oldest = pending[0] (the current oldest collected manifest; the
        successor of P); require P.epoch < oldest.epoch, else discard (forward
        chain epoch must increase).
      - Prepend P to pending; set cursor = P.previous_vk_root.
      - If the then-current last_accepted is Some(h) and
        cursor == Some(h.vk_root): chain complete; stop.
      - If cursor is None:
          * the then-current last_accepted is None -> chain complete (P is the
            first manifest); stop.
          * the then-current last_accepted is Some(_) -> the chain does not
            extend the held root; discard the whole pending chain and stop
            (PreviousRootMismatch).
      - Otherwise the round ends and the next round starts for the new cursor.
   d. If W expires with no accepted candidate, the round consumes one of the
      16 rounds and the next round re-sends for the same cursor.
3. If 16 rounds end without completion (including rounds whose window expired
   with no candidate), refuse with ChainFetchLimit { limit: 16 } without
   running step 4; the acquisition itself leaves held, the registry and the
   retained set unchanged (an ordinary-gossip manifest processed during the
   acquisition may have advanced them). The
   window length W is a local Class C timeout: it decides only when a fetch
   round is abandoned, never whether a valid chain is accepted.
4. Resolve pending in ascending epoch order (each predecessor was prepended, so
   index 0 is the oldest). An ordinary-gossip manifest processed during the
   acquisition may have advanced `last_accepted`: before each resolution, skip
   every pending manifest whose `epoch <= last_accepted.epoch` when
   `last_accepted` is `Some`, and stop without further resolution if
   `last_accepted` is already `T` (the target was accepted by ordinary gossip).
   If no pending manifest remains and `last_accepted` is not `T` (for example,
   ordinary gossip advanced `last_accepted` onto a competing branch whose epoch
   is at or above `T.epoch`), end the acquisition without accepting `T`: the
   acquisition's own state changes are zero and the caller keeps `T`'s §8 step 7
   refusal. When a pending manifest remains, `resolve_vk_manifest` enforces
   step 7 against the then-current `last_accepted`: a first remaining manifest
   whose `previous_vk_root` equals the held `last_accepted.vk_root` (or that is
   a first manifest when `last_accepted` is `None`) resolves, while a remaining
   front that does not extend the held chain — for example after ordinary
   gossip advanced `last_accepted` onto a competing branch — fails
   `PreviousRootMismatch` at step 7 as usual. Call resolve_vk_manifest once per
   remaining manifest with the then-current `last_accepted`. Stop at the first
   refusal; manifests resolved before it remain accepted (state advanced only
   by successful calls), and T MUST NOT be accepted unless every link from the
   held root to T resolved successfully.
```

- **Bound and state.** At most 16 fetch requests and at most 16 predecessor
  manifests are collected in one acquisition; each candidate is at most
  16_782_567 bytes (§5), and at most 16 candidates for the acquisition's
  mission received on a peer link to which the acquisition sent a request are
  decoded per acquisition; a manifest for another mission counts nothing and
  stays an ordinary §8 manifest. A node MAY
  retry a failed acquisition later with a fresh 16-round bound, subject to the
  acquisition start bounds above; it MUST NOT advance `last_accepted` to `T` on
  failure. Each request goes to one peer link and that peer replies at most
  once on the same link under its per-peer-link reply limit, so a request
  reaches one responder and its reply object is not flooded; no other node sees
  the directed request or reply object, and an accepted reply manifest is then
  forwarded normally under §7.
- **Interaction with ordinary gossip.** A predecessor may also arrive through
  normal `VkManifest` gossip while a fetch is pending. A manifest arriving on
  a link to which the acquisition sent no request is handled as an ordinary
  manifest under §8 (it may advance `last_accepted` and complete the chain that
  way) and does not consume the acquisition's candidate budget; only manifests
  for the acquisition's mission received on request-sent links are acquisition
  candidates, and a manifest for another mission is an ordinary §8 manifest on
  every link. If ordinary gossip advances `last_accepted` while an acquisition
  is in flight, step 4 skips pending manifests at or below the current
  `last_accepted.epoch` and resolves the rest against the then-current
  `last_accepted`; a competing branch still fails `PreviousRootMismatch`. Fetch
  is the pull path, not a second state machine.
- **Determinism.** Request sent, reply chosen, timing and which of two
  individually valid same-root candidates is processed first are network events
  (Class C); acceptance of a manifest is a function of its verified bytes, the
  authority, the caller's mission context, the held context bytes (including
  `issued_epoch`), the held chain state (`last_accepted`) and `current_epoch`
  (Class A).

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
  break per BLUEPRINT §Compatibility). The gateway signature is over the
  canonical DCS encoding of fields 1–12 (field id + value, in declaration
  order), including `vk_roots_root` (field 11) and `overlay_endpoints`
  (field 12); `signature` (field 13) is excluded. The encoding of field 12 is
  fixed: `[u8; 32]` fields are 32 raw bytes; an `OverlayEndpoint` (RFC-0851 §6)
  is the DCS struct of its five declared fields 1–5 (`u32_be(field_id)` then
  value: `transport_type` `u16` big-endian, `endpoint_hash` 32 raw bytes,
  `priority` `u16` big-endian, `bandwidth_class` `u16` big-endian, `flags`
  `u64` big-endian); `overlay_endpoints` is `DVEC<OverlayEndpoint>`
  (`u32_be(count)` then each endpoint), with the endpoints ordered strictly
  ascending by
  `(transport_type, endpoint_hash, priority, bandwidth_class, flags)` before
  encoding. That ordering is part of the signed preimage, not only of the
  Merkle computation. The five-field order refines RFC-0851 §4's
  `(transport_type, endpoint_hash)` order and replaces the same two-field
  order restated in RFC-0851 §10: it agrees with the first two components and
  resolves ties on the remaining three, and it governs both the signed
  preimage and the `transport_root` / cache sorting input. A version-2 decoder
  MUST require the decoded list to be strictly ascending in the five-field
  order and MUST verify the gateway signature over the received field bytes; a
  list with an adjacent pair not strictly ascending — including two entries
  equal in all five fields — is malformed and the advertisement is refused. A
  verifier MUST NOT sort or re-encode the received list before verifying,
  because re-encoding a non-canonical list would verify a preimage the sender
  did not sign. This replaces the shipped values-only preimage of fields
  1–10 that omits `overlay_endpoints`; a version-2 implementer MUST NOT reuse
  it. §Test Vectors gives a complete version-2 vector.
- **Committed set.** The set `S` is scoped to the advertisement's `network_id`: it contains one
  `(mission_id, vk_root)` pair for every mission on that network that the
  gateway serves and for which it holds `last_accepted` state; a gateway
  serving missions on several networks advertises each network's set in that
  network's advertisement; `vk_root` is that state's `last_accepted.vk_root`. Membership depends
  on `last_accepted` metadata, not on whether §7 has evicted the mission's
  retained manifest bytes: an evicted served mission stays in `S`, and a
  mission outside the served set is not in `S`. Pairs are sorted ascending by
  `mission_id` (lexicographic bytes); within one advertisement a `mission_id`
  appears at most once. An empty set is valid.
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
  over its own accepted manifest set for that advertisement's `network_id` (or
  with another gateway's root for the same `network_id`). Equal roots mean
  identical sets for that network; unequal roots mean the sets differ, which is a hint
  and not a fault or a proof about any single manifest (two gateways may serve
  different mission sets). A peer MUST NOT admit a proof or a manifest on the
  strength of an advertisement; manifests are still verified by §8 resolution.
  On a difference, a peer MAY issue `VkManifestFetch` requests with
  `wanted_vk_root = None` for missions it serves under §3's current-manifest
  acquisition, bounded by `MAX_CHAIN_FETCH` per acquisition and by §3's
  per-mission and per-peer-link acquisition start bounds; repeated or
  oscillating advertisements MUST NOT exceed those start bounds. When a gateway's accepted set changes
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
  at most 4 + 4 + 65 × n bytes (4 + 4 + n + 64k for k `Some` slots, and
  1048 at the maximum n = k = 16); records are at most
  64 × 262_209 = 16_781_376 bytes. The maximum format-`0x0002` manifest is
  therefore `143 + 1048 + 16_781_376 = 16_782_567` bytes; format `0x0001`'s
  maximum remains `16_781_587` bytes. The DGP `VkManifest = 0x0009` payload
  bound is `16_782_567` bytes over both versions. A decoder MUST refuse a
  format-`0x0001` manifest longer than `16_781_587` bytes before allocating it,
  and a format-`0x0002` manifest longer than `16_782_567` bytes.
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
  registry construction are those of RFC-0854p-a, except that §6's STWO
  structural validation extends step 6 for every STWO record in both formats
  (format `0x0001` included). `version` remains the format version, not a
  sequence; ordering stays the `previous_vk_root` chain plus a strictly
  increasing `epoch`.
- **Threshold's security premise.** The keys MUST be distinct and independently
  held; §2's strict ordering and uniqueness check enforces distinctness, but
  independent custody is a provisioning obligation (Implicit Assumptions Audit).
  More than `n − threshold` withheld keys leave fewer than `threshold` valid
  signers and prevent a new manifest (liveness), while fewer than `threshold`
  compromised keys cannot produce an accepted manifest (safety).
- **Context epoch is not in the signing preimage.** Neither the `v1` nor the
  `v2` preimage binds the `VkSigningContext.issued_epoch`. A replacement that
  keeps the same key layout and `threshold` therefore still verifies manifests
  signed under the superseded context; raising `threshold` refuses same-layout
  manifests whose valid slot count is below the new threshold
  (`InsufficientSignatures`), lowering `threshold` accepts those meeting the
  new threshold, and a replacement that changes the key count, a key value or
  slot positions refuses `VersionContextMismatch`, `SignerCountMismatch` or
  `InvalidSignature`. Under a single-key authority, replacing `signing_keys[0]`
  leaves format `0x0001` required, so an old-key format-`0x0001` manifest fails
  `InvalidSignature` at §8 step 3; under format `0x0002`, only a `Some` slot
  relying on a removed, replaced or moved key fails `InvalidSignature` while
  unaffected slots keep verifying. See §2's superseded-context residual.
  Removing a compromised key from `signing_keys`, not raising `threshold` or the
  context epoch alone, is what retires it: a `threshold` raise above the
  retained compromised count stops the retained keys alone from reaching
  `threshold`, but a retained key's slot still verifies and counts toward
  `valid` on any manifest that includes it.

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

- **DVEC count bound.** The count bound follows RFC-0859's 32-byte
  program-word vector and RFC-0854p-a §2's 262_144-byte key-size bound;
  RFC-0126's generic `N <= 64` production limit is scoped to its DQA and
  Decimal vectors (RFC-0112 §Production Limitations), and RFC-0859 already uses
  a `DVEC<32-byte>` with `MAX_PUBLIC_INPUTS = 1024`.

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
- **Effect on RFC-0854p-a's manifest test vector and shipped tests.**
  RFC-0854p-a §Test Vectors record 1 uses `verification_key = [0xAA, 0xBB, 0xCC]`
  for STWO, which does not decode as RFC-0859 §5.6.1's struct and fails this
  check with `InvalidStwoVerificationKey { vk_version: 1 }`. That vector remains
  a codec, `vk_root` and signature vector, but its STWO record 1 is not
  admissible under this RFC. Four shipped tests in `dot/pce/vk.rs` resolve
  STWO records with non-conformant keys and must be updated under §6 or expect
  `InvalidStwoVerificationKey`: `resolve_success_chain_and_epoch_boundary` and
  `failed_resolution_leaves_caller_registry_and_last_accepted_untouched` (which
  resolve the vector through `signed_vector_manifest()`), and
  `revocation_vectors` and `rotation_boundary_at_epoch_e` (which build STWO
  records with `verification_key = vec![0xAA]` or `vec![0xBB]` and resolve
  successfully). `resolve_refusals_and_context_checks` also consumes
  `signed_vector_manifest()` but refuses at steps 2–4 before step 6, so it needs
  no change; `signing_seed_preimage_sizes_and_bad_signature` consumes it without
  resolving. Each affected test either moves its resolution input to a
  conformant key (the §STWO Verification-Key Vector) or expects
  `InvalidStwoVerificationKey`; the codec/`vk_root` vector bytes themselves stay
  unchanged. §11 records the note.

### 7. Revocation Propagation and Superseded-Manifest Retention (F5)

```rust
/// Chain predecessors retained in addition to the current accepted manifest.
pub const VK_MANIFEST_RETENTION_DEPTH: usize = 16;
pub const VK_REVOCATION_PROPAGATION_SLA_EPOCHS: u64 = 2;
```

**Retention policy.** Retention applies to missions the node serves (§1). While
a node retains a served mission's chain, it MUST retain the canonical manifest
bytes of the current accepted manifest and up to its
`VK_MANIFEST_RETENTION_DEPTH = 16` existing chain predecessors it holds (at
most 17 manifests in total). "Existing chain predecessors" means predecessor
manifests of the accepted chain that the node actually holds; a chain with
fewer than 16 held predecessors satisfies this MUST by retaining all it holds,
and a chain shorter than 17 manifests does not require fetching missing
predecessors. It MAY prune older manifests beyond that window (and MUST keep
total retention bounded) but MUST NOT prune any existing manifest in the window
while it retains that mission's chain. Retention is per `(network_id, mission_id)` mission and holds exact
canonical bytes so the node can answer §3 requests; at the maximum `0x0002`
manifest size the window is at most
17 × 16_782_567 = 285_303_639 bytes per mission. While it retains that chain, a
node MUST answer a well-formed `VkManifestFetch` for `wanted_vk_root = None`
from the current accepted manifest even when it prunes older ones, except that
§3's per-peer-link reply limit drops an over-limit request without a reply.
Pruning a superseded manifest does not change record state: state is classified
from the current manifest at `current_epoch` (RFC-0854p-a §8, §9).

The retention and answer obligations above hold while the node runs and retains
the chain; they end or narrow only in five stated cases: (a) eviction under the
total bound below drops the whole chain until it is retained again; (b) a node
that refuses retention holds none for that mission (a local service drop,
below); (c) a restart may lose retained predecessors, so the window becomes the
manifests still held; (d) a chain re-accepted after eviction holds only the
manifests accepted since, its window again being the current manifest plus up
to 16 existing predecessors; and (e) removing the mission from the
served-mission set ends retention and the answer obligation for it, and the
chain is retained again only if a manifest for it is later retained. Across a restart, the held context bytes (§2) are
always required to persist; the canonical bytes of the current accepted
manifest (the manifest that carries `last_accepted.vk_root` and `epoch`, not
merely that metadata pair) are required to persist as well whenever the node
holds them — that is, in every case other than (a) and (b). A chain in case (a)
or (b) retains no manifest bytes, so for it only the `last_accepted` metadata
pair (and the context) is required to persist, and the node serves no manifest
for that mission until a manifest for it is retained again. A chain in case
(c) or (d) holds the current manifest, so its current-manifest bytes are
required to persist; only the lost predecessors are absent. A restart that loses retained
predecessors ends service for those missing manifests, and the node MUST NOT
report a manifest it does not hold as retained. The protocol never accepts or
retains a manifest at or below `last_accepted.epoch` (§8 step 7 requires a
strictly increasing epoch, and §3 refuses a target at or below the held epoch
without sending a fetch), so a lost predecessor stays missing until the chain
advances past it or it is supplied out of band.

**Total retention bound.** Retention is also bounded per node over its
served-mission set (§1). A node MUST configure a finite maximum mission count M
of served mission chains whose manifest bytes it retains, with M at least 1,
and a finite per-node storage cap. The required 17-manifest windows of all
retained chains MUST occupy at most M × 285_303_639 bytes (one chain's
worst-case window is 17 × 16_782_567 = 285_303_639 bytes), and the configured
storage cap MUST be at least M × 285_303_639 bytes. A node that keeps older
manifests beyond the 17-manifest window (the permission to prune older
manifests above) MUST count those extra
bytes against that cap and MUST keep total retained manifest bytes within it.
Only a served mission can be retained, so a mission the node does not serve
cannot consume a retention slot or trigger eviction. Every acceptance that
would grow retained manifest bytes — accepting a first manifest for a served
mission, a successor for an already-retained chain, a re-acceptance after
eviction, or a successor that begins retention after a refused-retention drop —
MUST check M and the storage cap and, when either would be exceeded,
first account for the accepted chain (a successor replaces its chain's existing
count and byte total with the new window; a first manifest or re-acceptance
installs and counts the chain), then prune optional older manifests beyond a
chain's 17-manifest window and evict whole other retained served mission chains
in the order below until both bounds are satisfied (retained chains at most M,
total retained bytes at most the cap); the chain whose manifest is being
accepted is never an eviction candidate. Eviction order is the chain
whose `last_accepted.epoch` is lowest, ties broken by the lexicographically
lowest `(network_id, mission_id)` pair. Evicting a chain drops all retained manifest bytes for
that mission and ends its retention and responder obligations until a manifest
for it is retained again; eviction MUST NOT change any mission's
`last_accepted` or `VerifierRegistry` and MUST NOT change its membership in the
§4 set `S`. A node MAY keep fewer served missions than the maximum by refusing
retention for a mission's chain; such refusal is a local service drop (Class
C), not a manifest-resolution refusal of §8.

**What the retention window serves.** A responder that has retained every acceptance from `M_{max(0, c−16)}`
through its current manifest `M_c` holds at least
`M_{max(0, c−16)} … M_c`, so it can answer a request for `M_i` only when it
currently retains `M_i`; that window is the guaranteed minimum. A
responder that keeps older manifests beyond the 17-manifest window (the
permitted optional retention in **Total retention bound**) may retain and
answer for manifests older than `M_{max(0, c−16)}` when it actually holds
them. A chain that restarted and lost predecessors (case (c)), an evicted chain
re-accepted under case (d), and a node that refused retention (case (b)) hold
only the manifests actually still held; for those the retained manifest set is
whatever is actually retained, not the formula. For a gap `g = n − k >= 2`, a requester
that holds `M_k` and targets `M_n` has §3 fetch the predecessors
`M_{n−1} … M_{k+1}`, which is `g − 1` manifests, and the oldest needed manifest
is `M_{k+1}`; for `g = 1` no predecessor is fetched (step 1's check passes
when the target extends the held root, or refuses `NonMonotonicEpoch` without
a fetch). Given one reply per request that is not dropped
by the responder's per-peer-link reply limit, no discarded candidate, and no
concurrent ordinary gossip advancing `last_accepted` onto a competing branch,
§3's 16-round and 16-candidate budgets allow an acquisition to complete only
for `g <= 17`; a discarded candidate consumes the candidate budget, so `g = 17`
leaves no slack for one. For `g <= 17`, one responder that has retained every
acceptance from `M_{max(0, c−16)}` through `M_c` and keeps only the
17-manifest window can supply the bytes of that whole set iff `n − 1 <= c <= n + 17 − g`: a responder at the target (`c = n`)
that has retained the window serves any gap up to 17, and a responder ahead of
the target by `d = c − n >= 0` serves gap `g` when it retains the window and
`d <= 17 − g`; a responder that retained older manifests may serve a set
outside that inequality when it still holds every needed manifest. This is the
guaranteed-minimum availability condition behind G2 for a chain that has
retained that window, assuming in-budget replies and selection of that
responder. A
"reachable responder" here is a peer on a directly connected link: §3 permits a
requester to ask only one directly connected peer per request, so a needed
manifest held only by a non-neighbour is unreachable unless ordinary manifest
gossip supplies it. A node obtains `ChainFetchLimit` from §3 when the
acquisition does not reach the held root or the first manifest within its
16-round and 16-candidate budget; its causes include both chain-side and
requester-side limits: `g > 17`; a needed manifest in `M_{n−1} … M_{k+1}`
held by no directly connected peer and supplied by no ordinary gossip; a needed
reply dropped by the per-peer-link reply limit; and a discarded candidate
consuming enough of the 16-candidate budget that the chain cannot complete.
Because §3 step 2a may choose a different peer each round, one responder need
not hold the whole set: several directly connected responders may supply
different links of the chain, so the single-responder `iff` above is sufficient
for one responder to serve the chain, not necessary, and peer selection and
reply timing are Class C and likewise decide whether a needed responder is
asked in time. `ChainFetchLimit` is therefore the outcome when the budget ends
without completion, not a proof that no responder holds the chain.

**Propagation.** A node that accepts a manifest MUST immediately forward its
canonical bytes as a `VkManifest = 0x0009` object in the mission's `MISSION`
domain to its connected peers, and while the manifest is retained it MUST
answer fetch requests for it (§3), with the reply sent on the requesting peer
link under §3's per-peer-link reply limit. This forwarding obligation applies to every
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

**First-manifest freshness residual.** A node whose `last_accepted` is `None`
accepts any manifest with `previous_vk_root = None` as its first accepted
manifest at RFC-0854p-a §8 step 7, so an older first manifest whose records
were later revoked can be replayed to a fresh node and those records are
Active at the shared `current_epoch` until a newer manifest arrives. The
arrival source is not an acceptance input: acceptance remains a function of
the candidate bytes, the authority, the caller's mission context, held state
and `current_epoch` (§8), so a responder to a `wanted_vk_root = None`
acquisition can return an older first manifest and the node accepts it. As a
local provisioning measure a fresh node SHOULD obtain its first manifest for a
served mission through the mission admission channel and MUST persist the
canonical bytes of the held current manifest (the manifest carrying
`last_accepted.vk_root` and `epoch`, not merely that metadata pair) across
restarts. A `wanted_vk_root =
None` acquisition does not bootstrap an arbitrarily deep chain from a conforming
responder: that responder's reply is its current `M_c` and the acquisition
collects at most the 16 predecessors `M_{c-1} … M_{c-16}`, so it can reach a
first manifest only when the chain has at most 16 predecessors (`c <= 16`); a
deeper chain needs the mission admission channel (or out-of-band delivery of
the chain). A malicious responder can return an older first manifest directly,
as stated above, and the node then advances by ordinary
forward resolution. Rollback of a fresh node before any manifest is accepted is an
accepted residual inherited from RFC-0854p-a §8 step 7 (Implicit Assumptions
Audit, Decision Table).

### 8. Determinism Requirements

Every decode, hash, signature verification, context check, threshold count,
STWO structural check and per-manifest resolution step is Class A: given the
same manifest or context bytes, the same `ProvisionedVkAuthority`, the same
caller mission context, the held context bytes (including `issued_epoch`), the
held chain state (`last_accepted`) and the same `current_epoch`, two
nodes MUST produce identical results, identical
`VerifierRegistry` entries for the resolution-determined fields (`proof_system`,
`verification_key`, `registered_at`, `expires_at`), excluding the caller-set
local `backend` handle, and identical refusals. Context validation's optional `mission_root_key` is a local
input that no acceptance step consumes; manifest acceptance depends on the
candidate manifest bytes, the provisioned authority, the caller's mission
context, the held context bytes (including the held context's `issued_epoch`),
the held chain state (`last_accepted`) and `current_epoch`, and context
acceptance depends on the candidate context bytes, the caller's mission
context and the held context bytes. The channel or peer that delivered a first context or first manifest is not an
acceptance input.
Chain-fetch
requests, responses, forwarding and advertisement propagation are Class C
network events. Given the same authority, caller mission context, held
state (`last_accepted`) and `current_epoch`, the set of manifests a node holds,
the order in which they arrive, the candidates it receives within the fixed
16-candidate budget, its served-mission set and its total retention capacity
(§7) may differ across nodes without changing any per-manifest
decision for a served mission. Held state is an acceptance input: two nodes on
different held forks can reach different verdicts for the same candidate (one
accepts, the other refuses `PreviousRootMismatch`), as the next sentences
state.
Delivery order therefore decides which of two competing authority-signed forks
is accepted first: the first accepted manifest becomes `last_accepted`, and a
competing fork whose predecessor is no longer held is refused as
`PreviousRootMismatch`, exactly as in RFC-0854p-a §8. Once a node's held chain
is fixed, every later per-manifest decision is deterministic; the set of
manifests a node holds is not consensus state. For a fixed authority, fixed
held state and one fixed candidate manifest, the acceptance or refusal verdict
consults no wall-clock time, arrival order or responder identity. Which
candidate is presented first when two individually valid same-root manifests
with different `previous_vk_root` values arrive on a request-sent link is a
Class C selection: one may complete the chain while the other ends with
`PreviousRootMismatch`. The other Class C rules — rate windows, `W`, `W_none`,
acquisition start bounds, responder choice, and the delivery order that decides
which of two valid competing forks becomes held first — decide only which
candidates are attempted and in which order they reach that deterministic
rule, never the verdict on a fixed chosen candidate. Signing
(`VkSigningContext` by the creator, `VkManifest` by the signing authority) is
Class B and never consensus-ordered.

### 9. RFC-0008 Execution Class Mapping

| Operation                                                                        | Class   | Rationale                                                                                                                                                                                                                                                                                                                           |
| -------------------------------------------------------------------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `VkSigningContext` encode / decode                                               | Class A | Canonical byte encoding                                                                                                                                                                                                                                                                                                             |
| Creator context signature verify                                                 | Class A | Consensus-critical authentication                                                                                                                                                                                                                                                                                                   |
| Creator context signature sign                                                   | Class B | Deterministic but not consensus-ordered                                                                                                                                                                                                                                                                                             |
| Mission-hash recomputation                                                       | Class A | Deterministic BLAKE3 over genesis fields                                                                                                                                                                                                                                                                                            |
| `VkManifest` `0x0002` decode / encode                                            | Class A | Canonical byte encoding                                                                                                                                                                                                                                                                                                             |
| `VkManifestFetch` decode / encode                                                | Class A | Canonical byte encoding                                                                                                                                                                                                                                                                                                             |
| Threshold signature verification                                                 | Class A | Consensus-critical authentication                                                                                                                                                                                                                                                                                                   |
| Threshold manifest slot signing                                                  | Class B | Deterministic but not consensus-ordered                                                                                                                                                                                                                                                                                             |
| STWO verification-key structural check                                           | Class A | Deterministic byte-shape validation                                                                                                                                                                                                                                                                                                 |
| Fetch cursor and wanted-root computation                                         | Class A | Deterministic given the held root, target and chain state                                                                                                                                                                                                                                                                           |
| Chain fetch transport and delivery                                               | Class C | Network timing and responder choice are random                                                                                                                                                                                                                                                                                      |
| Context validation and acceptance (§2 steps 1–8)                                 | Class A | Deterministic over context bytes, caller mission context and held context bytes                                                                                                                                                                                                                                                     |
| Replacement acceptance and registry clear                                        | Class A | Deterministic over context bytes and held authority/registry; the registry becomes empty                                                                                                                                                                                                                                            |
| Version-2 advertisement decode, endpoint-order check and signature verify        | Class A | Canonical bytes and Ed25519 verification                                                                                                                                                                                                                                                                                            |
| `vk_roots_root` comparison                                                       | Class A | Equality of two deterministically computed roots for the same advertisement `network_id`                                                                                                                                                                                                                                            |
| Fetch reply selection (format narrowing, lowest epoch, canonical-byte tie-break) | Class A | Deterministic over the responder's retained manifests for the requested mission — after §3's format narrowing when the responder serves the mission and holds its authority — using lowest epoch and canonical-byte tie-break; the §7 retained-set cases decide which manifests are present, and whether a reply is sent is Class C |
| `vk_roots_root` computation                                                      | Class A | Domain-separated BLAKE3 over sorted entries                                                                                                                                                                                                                                                                                         |
| Gateway advertisement propagation                                                | Class C | Transport-dependent                                                                                                                                                                                                                                                                                                                 |
| Acquisition start windows and per-peer-link reply limits                         | Class C | Local configured bounds and arrival timing decide whether a request is dropped                                                                                                                                                                                                                                                      |
| Fetch reply-wait windows (`W`, `W_none`), retry timing and fork delivery order   | Class C | Local timeouts and arrival order decide timing and which valid fork is held first; the verdict on one fixed candidate or fork is Class A                                                                                                                                                                                            |
| Duplicate-root candidate arrival order on request-sent links                     | Class C | Delivery order decides which individually valid candidate is processed first; the verdict on the chosen candidate is Class A                                                                                                                                                                                                        |
| Retention refusal and optional older-manifest retention                          | Class C | Local service policy decides whether a chain or optional older manifests are kept; given the retained set, window selection and eviction ordering are Class A                                                                                                                                                                       |
| Retained window selection (§7 retained-set cases (a)–(e))                        | Class A | Deterministic current + 16 held predecessors from the accepted chain; which manifests are present depends on the §7 cases (eviction, refused retention, restart loss, re-acceptance, removal from the served set), not on any per-candidate verdict                                                                                 |
| Retention eviction and optional-manifest pruning                                 | Class A | Deterministic order over retained chains' `last_accepted.epoch` and `(network_id, mission_id)` given the node's local retention choice; capacity parameters M and the byte cap are local configuration                                                                                                                              |
| Revocation forwarding                                                            | Class C | Network timing and redundancy are random                                                                                                                                                                                                                                                                                            |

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
  `threshold > signing_keys.len()` → `InvalidThreshold`. No acceptance step
  consumes `mission_root_key`: a first or replacement context is accepted on the
  creator signature even when the caller's stored `mission_root_key` is stale
  or superseded, and a local derived-key comparison is advisory only.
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
  responder; no error variant is returned to its sender (the sender is not authorized and no negative response exists).
- Every refusal leaves `last_accepted`, retained manifests, the held context
  and `VerifierRegistry` unchanged, except that §3 step 4 keeps manifests
  already accepted by successful resolutions before a later link fails.

### 11. Superseded and Extended RFC Sentences (Applied on Acceptance)

The following edits were applied on acceptance (2026-12-26), following the
pattern of RFC-0854p-a §13's acceptance-edit table.

| Document                                                                                                                                         | Current sentence (summary)                                                                                                                                                                                                                                                                                                          | Change applied on acceptance                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0854p-a §3                                                                                                                                   | "`version` … MUST be `0x0001`; other values are `Malformed`"                                                                                                                                                                                                                                                                        | Accept `0x0001` and `0x0002` selected by authority kind; `0x0002` is the RFC-0854p-b §5 threshold layout; other versions remain `Malformed`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0854p-a §3 and §8                                                                                                                            | Maximum manifest / DGP payload length is `16_781_587` bytes                                                                                                                                                                                                                                                                         | `0x0001` remains `16_781_587`; `0x0002` is at most `16_782_567`; the `VkManifest = 0x0009` payload bound is `16_782_567`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| RFC-0854p-a §3 (`VkManifest` signature field, field table and maximum-length overhead)                                                           | `pub signature: [u8; 64]` with doc comment "Ed25519 signature by the mission VK signing key (§5)"; field 8 `signature` is "64 raw bytes"; fixed manifest overhead is 179 bytes with `previous_vk_root = None` and 211 bytes with `Some`                                                                                             | Qualify format `0x0001` as keeping one `[u8; 64]` field-8 signature and the 179/211-byte overhead; for format `0x0002` field 8 is a fixed-slot signature list `DVEC<Option<[u8; 64]>>` with one slot per authorized key and an absent-slot tag `0x00` (RFC-0854p-b §5), the struct doc comment and field-8 row describe both formats, and the format-`0x0002` fields-1–7 fixed overhead is 111 bytes with `previous_vk_root = None` and 143 bytes with `Some`, and field 8 adds at most `4 + 4 + 65n` bytes (1048 at `n = 16`), so the format-`0x0002` total fixed overhead with `Some` at `n = 16` is `143 + 1048 = 1191` bytes; the maximum-length sentence keeps format `0x0001`'s `16_781_587` bound while format `0x0002`'s bound is `16_782_567` (row above).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| RFC-0854p-a §5 and §8                                                                                                                            | Verifier receives `vk_signing_public_key` out of band; `resolve_vk_manifest` takes `vk_signing_public_key: &[u8; 32]`                                                                                                                                                                                                               | Replaced by RFC-0854p-b §2's `VkSigningContext` / `ProvisionedVkAuthority`; `resolve_vk_manifest` takes `&ProvisionedVkAuthority` (single-key authority is the exact generalization of the old input).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §8 steps 1 and 3                                                                                                                     | Step 1 decodes `version == 0x0001`; step 3 verifies the signature over `"cipherocto/vk/manifest/v1" \|\| unsigned manifest` with `vk_signing_public_key`                                                                                                                                                                            | Step 1 decodes `0x0001` or `0x0002` per the version field; step 3 requires version/authority match and applies RFC-0854p-b §5's signature-count and threshold rule; format `0x0001` keeps the `v1` domain tag and preimage while format `0x0002` uses `VK_MANIFEST_V2_SIGNING_DOMAIN` and the fields-1–7 preimage of RFC-0854p-b §5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0854p-a §5 (Signing preimage)                                                                                                                | `"cipherocto/vk/manifest/v1" \|\| dcs_struct(manifest fields 1 through 7, in order)` is stated unconditionally as the signing preimage                                                                                                                                                                                              | Qualify the single-key format `0x0001` as keeping that `v1` tag and preimage; state that format `0x0002` signs `VK_MANIFEST_V2_SIGNING_DOMAIN \|\| dcs_struct(fields 1 through 7)` per RFC-0854p-b §5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §5 (Signature construction and verification)                                                                                         | "The signature is an Ed25519 signature over the preimage bytes produced with `vk_signing_seed` and verified with `vk_signing_public_key`"                                                                                                                                                                                           | Qualify to format `0x0001` (single-key authority), where the one signature is produced with the derived seed and verified with the derived public key; for format `0x0002` each present slot is an Ed25519 signature over the RFC-0854p-b §5 fields-1–7 preimage verified against `authority.signing_keys[i]` with at least `threshold` valid slots (RFC-0854p-b §5, §8 step 3).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| RFC-0854p-a §8 step 6                                                                                                                            | Per-system validity, non-overlap and revoked-record bounds                                                                                                                                                                                                                                                                          | Extended with RFC-0854p-b §6's STWO structural validation for every `proof_system_id = 0x0001` record, refusing with `InvalidStwoVerificationKey`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| RFC-0854p-a §9                                                                                                                                   | Recovery semantics: a node that missed an intermediate "MUST obtain the predecessor first or ask a peer for the manifest chain"                                                                                                                                                                                                     | Points to §3's `VkManifestFetch = 0x000A` procedure.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0854p-a §Implicit Assumptions Audit                                                                                                          | "`vk_signing_public_key` is delivered to the verifier through a trusted channel … no shipped delivery path exists"                                                                                                                                                                                                                  | Replaced with §2's creator-signed provisioning context and its verification procedure (still specified-not-shipped until an implementation mission lands).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| RFC-0854p-a §Future Work                                                                                                                         | Entries F1–F5                                                                                                                                                                                                                                                                                                                       | Replaced by pointers to §2–§7 of this RFC; remaining open items are this RFC's §Future Work.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0854p-a §10 (Determinism Requirements)                                                                                                       | "given the same manifest bytes and `current_epoch`, two nodes MUST build byte-identical `VerifierRegistry` contents or fail with the same `VkError`"                                                                                                                                                                                | Qualify the registry-determinism sentence to the resolution-determined entries (`proof_system`, `verification_key`, `registered_at`, `expires_at`), excluding the caller-set local `backend` handle, and name the consumed inputs: candidate manifest or context bytes, the provisioned `ProvisionedVkAuthority`, the caller mission context, the held context bytes (including `issued_epoch`), the held chain state (`last_accepted`) and `current_epoch` (RFC-0854p-b §8).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| RFC-0854p-a §Design Goals (G3) and §Roles and Authorities                                                                                        | The VK signing key row says "derived from `mission_root_key`"; the Manifest publisher role is "holder of the VK signing private key"; Authorities say "a holder of `mission_root_key` can derive that key … A compromised `mission_root_key` is therefore total authority over VK admission"                                        | State that the signing authority is the creator-provisioned `ProvisionedVkAuthority`: a single-key authority's key is derived from `mission_root_key` as before, while a multi-key authority's keys are independently generated and creator-authorized, so a compromised `mission_root_key` does not grant multi-key signing authority; a multi-key manifest is published by holders of at least `threshold` authorized keys.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| RFC-0854p-a §5                                                                                                                                   | "The VK signing key is derived from the mission root key per RFC-0853 §1.1's HKDF-BLAKE3"; the shipped seed is derived "only by the manifest signer from the provisioned mission root key"                                                                                                                                          | Scope the derivation to a single-key authority (format `0x0001`); add that a multi-key authority (format `0x0002`) signs with independently generated creator-authorized keys per RFC-0854p-b §2 and §5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RFC-0854p-a §7 (Compromised VK signing key)                                                                                                      | "recovering from a compromised VK signing key requires rotating the mission root key per RFC-0853 §12 … This RFC defines no separate VK-signing-key successor message"; the bullet also states "A manifest signed by a superseded VK signing key is `InvalidSignature` under the current mission context"                           | State that single-key recovery rotates the mission root key as before, while multi-key recovery is the creator issuing a replacement `VkSigningContext` with a higher `issued_epoch` and a new authorized key set (RFC-0854p-b §2); delete the sentence "A manifest signed by a superseded VK signing key is `InvalidSignature` under the current mission context" and instead state that a replacement that keeps the same key layout and `threshold` still verifies correctly chained manifests signed with a retained key (the manifest preimage does not bind the context, RFC-0854p-b §2, §5), raising `threshold` refuses same-layout manifests whose valid slot count is below the new threshold, while a replacement that changes the key count refuses format or count by `VersionContextMismatch` or `SignerCountMismatch` (a same-count key-value or slot-position change refuses the affected `Some` slot by `InvalidSignature` and leaves unaffected slots verifying); under format `0x0002` only a `Some` slot relying on a removed, replaced or moved key fails by `InvalidSignature` while unaffected slots keep verifying, and under a single-key authority a replacement changing `signing_keys[0]` keeps format `0x0001` and makes an old-key format-`0x0001` manifest fail `InvalidSignature`; state that lowering `threshold` accepts same-layout manifests meeting the new threshold; so retiring a compromised key requires removing it from `signing_keys` (a `threshold` raise alone does not deny a retained key's slot). |
| RFC-0854p-a §Implicit Assumptions Audit (derived-authority row) and §Security Considerations                                                     | The provisioned `vk_signing_public_key` "is the mission's derived VK authority"; the security bullet says the mission derives it from `mission_root_key` (§5)                                                                                                                                                                       | Reword both to the creator-signed provisioning context: a single-key authority's key equals the derived key and a compromised `mission_root_key` is total authority for it; multi-key keys are independently generated and creator-authorized, and replacement is a new creator-signed context.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| RFC-0854p-a §Adversary Analysis (Decision Table, manifest signature row)                                                                         | Cost and defense assume "mission-derived VK signing key" and "one Ed25519 signature plus the `mission_root_key` secret"; residual says "recovery via RFC-0853 §12"                                                                                                                                                                  | Qualify the row for the single-key authority; state that a multi-key authority requires `threshold` distinct independent keys, and that recovery for either kind is a creator-signed replacement `VkSigningContext` (RFC-0854p-b §2).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0854p-a §8 fork prose, §Implicit Assumptions Audit (`previous_vk_root` row) and §Adversary Analysis (Decision Table, `previous_vk_root` row) | "Forking the chain by a holder of the mission root key is possible because the key is the authority"; "a mission-root-key holder can publish two divergent manifests"; "a root-key holder can fork (documented)"                                                                                                                    | Qualify each to the signing authority: for a single-key authority the `mission_root_key` holder; for a multi-key authority a quorum of at least `threshold` authorized keys. Detection and refusal remain the root/epoch comparison of §8 step 7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0854p-a §12                                                                                                                                  | `VkError` variants end at `NonMonotonicEpoch`                                                                                                                                                                                                                                                                                       | Add `VersionContextMismatch`, `SignerCountMismatch`, `InsufficientSignatures`, `InvalidStwoVerificationKey` and `ChainFetchLimit` (RFC-0854p-b §10).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| RFC-0854p-a §Test Vectors                                                                                                                        | Manifest vector record 1 uses `verification_key = [0xAA, 0xBB, 0xCC]` for STWO                                                                                                                                                                                                                                                      | Note that the vector is a codec/`vk_root`/signature vector; under §6 its STWO record 1 fails with `InvalidStwoVerificationKey { vk_version: 1 }`. Every shipped test in `dot/pce/vk.rs` that resolves a STWO record with a non-conformant key is updated to a conformant key (the §STWO Verification-Key Vector) or to expect `InvalidStwoVerificationKey`: `resolve_success_chain_and_epoch_boundary`, `failed_resolution_leaves_caller_registry_and_last_accepted_untouched`, `revocation_vectors` and `rotation_boundary_at_epoch_e` (`resolve_refusals_and_context_checks` refuses before step 6 and needs no change); the codec/`vk_root` vector bytes stay unchanged; and state that the Rotation and Revocation Refusal Vectors rows whose expected outcome is an accepted or `Ok` result (state `Active` accepted, the `Revoked`/`Expired` omissions that resolve without failing, and the zero-Active `Ok(ResolvedVk)`) carry a conformant STWO key, or are taken to name a non-STWO `proof_system_id`, when their record is STWO so they still resolve after RFC-0854p-b §6.                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §Out-of-scope roles                                                                                                                  | "DGP payload-kind allocation" narrows the reserved range to `0x000A-0xFFFF`                                                                                                                                                                                                                                                         | Narrow the reserved range to `0x000B-0xFFFF` after recording `VkManifestFetch = 0x000A`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RFC-0854p-a §8 carrier comment                                                                                                                   | Code comment says `VkManifest = 0x0009` narrows the reserved range to `0x000A-0xFFFF`                                                                                                                                                                                                                                               | Update the comment to `0x000B-0xFFFF`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §Performance Targets, §Security Considerations, §Adversary Analysis (Decision Table)                                                 | Manifest size bound stated as `16_781_587` bytes without version qualification; §Security says "§8's signature and chain checks drop them after one Ed25519 verify"; the Decision Table cells say "one verify per manifest" and "unsigned manifests fail after one verify"                                                          | Qualify every copy of the `16_781_587` bound as format `0x0001`'s bound and add that format `0x0002` raises the maximum to `16_782_567` bytes (RFC-0854p-b §5); qualify the one-Ed25519-verify sentence and both Decision Table cells ("one verify per manifest", "unsigned manifests fail after one verify") to format `0x0001`, with format `0x0002` costing up to 16 verifies.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0854p-a §Performance Targets (Manifest signature verification row)                                                                           | Manifest signature verification target `< 5 ms` for one Ed25519 verify                                                                                                                                                                                                                                                              | Qualify `< 5 ms` as the single-key format-`0x0001` target; a multi-key format-`0x0002` manifest verifies up to 16 slots and targets `< 80 ms` (RFC-0854p-b §Performance Targets).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0854p-a §3 (Format version and ordering), §6 (Rotation), §8 prose, §3 struct doc comment                                                     | Four places state the manifest format is fixed to `0x0001`: the `VkManifest.version` struct doc comment "Manifest format version; MUST be 1"; "`version` is the manifest format version and is fixed to `0x0001`"; "The manifest format `version` is fixed at `0x0001`"; "`version` is the fixed format version (`0x0001`, §3)"     | State that `0x0001` is the single-key format and `0x0002` is the multi-key threshold format, selected by the provisioned authority kind (RFC-0854p-b §5), in all four places including the struct doc comment; version remains a format discriminator, not a sequence.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| RFC-0854p-a §Forward compatibility                                                                                                               | "Only a `VkRecord` or `VkManifest` field addition changes the manifest `version` (`0x0002`)"                                                                                                                                                                                                                                        | Add that a change of signing authority kind also selects a manifest version: `0x0002` is the threshold format (RFC-0854p-b §5), while a later field addition bumps the version again.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RFC-0854p-a §12 (final paragraph)                                                                                                                | "Every variant is a refusal; none is recoverable by retry with the same inputs"                                                                                                                                                                                                                                                     | Qualify to the manifest-resolution variants: every variant returned by `resolve_vk_manifest` is a refusal, none recoverable by retry with the same inputs; `ChainFetchLimit` is an acquisition error returned by RFC-0854p-b §3, not by `resolve_vk_manifest`, and a later fresh acquisition is allowed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RFC-0854p-a §Security Considerations (STWO VK content bullet)                                                                                    | "This RFC does not validate that a STWO `verification_key` bytes decode as RFC-0859 §5.6.1's struct; the backend's admission validates it when reading the key"                                                                                                                                                                     | Replaced by RFC-0854p-b §6: every STWO record's key is structurally validated at manifest admission (step 6) and refuses the manifest with `InvalidStwoVerificationKey`; proof-time program equality stays with the backend.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| RFC-0854 §8 (VK Relationship to OCrypt)                                                                                                          | "The VK signing key is derived from the mission root key by RFC-0854p-a §5"                                                                                                                                                                                                                                                         | Qualify to a single-key authority; a multi-key authority's keys are independently generated and creator-authorized per RFC-0854p-b §2 and §5.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| RFC-0852 §3, §Forward Compatibility                                                                                                              | "`0x000A-0xFFFF`: Reserved for future use" in the enum and "values 0x000A-0xFFFF for future types" in §Forward Compatibility; §10 says "A single object MAY propagate via Telegram + Discord + Matrix + QUIC + Nostr + Bluetooth simultaneously"                                                                                    | Record `VkManifestFetch = 0x000A`; the reserved range becomes `0x000B-0xFFFF` in §3 and in §Forward Compatibility. Add both a `VkManifest = 0x0009` row and a `VkManifestFetch = 0x000A` row to the Gossipable Payloads table. State in §6 that `VkManifestFetch` is sent to one directly connected peer with `FLAG_DIRECTED` and `ttl_hops = 1`, is not gossiped or relayed, and its reply returns on the same peer link, and that `VkManifestFetch` and its reply are exempt from §10 multi-transport amplification and use one peer link only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| RFC-0851 §4                                                                                                                                      | `GatewayAdvertisement` fields end `trust_root, overlay_endpoints, signature`; test vector uses `version = 1`; "All Merkle roots (`capabilities_root`, `transport_root`, `route_root`, `trust_root`) use the same algorithm"; the shipped `to_signing_bytes` signs the raw values of fields 1–10 only (omitting `overlay_endpoints`) | Add `vk_roots_root: [u8; 32]` as field 11 after `trust_root` (shifting `overlay_endpoints` to 12 and `signature` to 13), set `version = 2`, replace the version-1 prose test vector with the §Test Vectors version-2 GADV vector (400-byte DCS preimage, its BLAKE3 hash, signer seed and signature, with two `overlay_endpoints` pinning the primary `transport_type` order; the five-field tie-break is exercised by the refusal vectors), replace RFC-0851 §4's "Endpoint ordering by `(transport_type, endpoint_hash)`" with RFC-0854p-b §4's five-field refinement (§10's second copy of the two-field order is replaced by the next row), state the field-12 DVEC/`OverlayEndpoint` encoding, state that the signature covers the canonical DCS encoding of fields 1–12 (field id + value, including `overlay_endpoints`) and that the shipped values-only fields 1–10 preimage is replaced, and state that `vk_roots_root` is excluded from the list of roots using the RFC-0851 §4 algorithm and follows RFC-0854p-b §4's domain-separated tree.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RFC-0851 §10                                                                                                                                     | `GatewayCacheEntry.endpoints` doc comment and the **Determinism Requirement** both say `endpoints` MUST be sorted by `(transport_type, endpoint_hash)` before Merkle root computation to compute `transport_root`                                                                                                                   | Replace that two-field order with RFC-0854p-b §4's five-field order in both places and state that the five-field order governs `transport_root` and gateway-cache sorting, so a list tying on `(transport_type, endpoint_hash)` has a deterministic order and a §10-following node agrees with a §4 verifier.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| RFC-0851 §5                                                                                                                                      | Capability bitmask unchanged                                                                                                                                                                                                                                                                                                        | No change; `vk_roots_root` allocates no capability bit.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

**Shipped copies flagged for the implementation mission** (code, not acceptance
edits): `crates/octo-network/src/dgp/object.rs:21-22` comments that a
`VkManifest = 0x0009` payload is at most `16_781_587` bytes, and
`crates/octo-network/src/dot/pce/vk.rs:22` defines
`MAX_VK_MANIFEST_LEN: usize = 16_781_587`, and
`crates/octo-network/src/dot/pce/vk.rs:267` comments `VkManifest.version`
"Manifest format version; MUST be 1"; all three are format-`0x0001` statements.
When format `0x0002` lands the shared payload bound and module constant become
`16_782_567`, while the format-`0x0001` decode path MUST still refuse input
longer than `16_781_587` bytes (§5, Key Files).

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

| Metric                                          | Target                          | Notes                                                                                                                                                                                     |
| ----------------------------------------------- | ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `VkSigningContext` decode and validation        | < 5 ms                          | Two BLAKE3 digests and one Ed25519 verify                                                                                                                                                 |
| STWO structural validation per record           | < 1 ms                          | Linear over ≤ 262_144 bytes; ≤ 8_191 words                                                                                                                                                |
| Format-`0x0001` manifest signature verification | < 5 ms                          | One Ed25519 verify (RFC-0854p-a §Performance Targets)                                                                                                                                     |
| Format-`0x0002` manifest verification           | < 80 ms                         | Up to 16 slot verifies at < 5 ms each; typically 2–3                                                                                                                                      |
| `vk_roots_root` computation                     | O(M log M)                      | Sort by `mission_id` within the advertisement's network, then BLAKE3 over M entries; M = advertised missions on that network                                                              |
| Manifest retention window                       | ≤ 285_303_639 bytes             | 17 × 16_782_567 worst case per mission (current + 16 predecessors)                                                                                                                        |
| Total retained manifest storage per node        | ≤ configured finite storage cap | Required windows ≤ M × 285_303_639 for a configured mission count M ≥ 1; cap ≥ M × 285_303_639; older manifests count against the cap; deterministic eviction until both bounds hold (§7) |
| Chain acquisition                               | ≤ 17 manifests                  | Target T plus at most 16 fetched predecessors; bounded rounds and bytes                                                                                                                   |

## Implicit Assumptions Audit

| Assumption                                                                                                             | Where Relied Upon          | Blast Radius if False                                                                                                                                                                                                                                                                                                                                          | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ---------------------------------------------------------------------------------------------------------------------- | -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The mission creator's Ed25519 key is the mission's provisioning authority                                              | §2, §Roles and Authorities | High: a forged creator signature accepts an attacker's signing key set                                                                                                                                                                                                                                                                                         | Creator signature, identity derivation and mission-hash recomputation all run before the authority is returned (§2 steps 4–6). A compromised creator key is total authority over provisioning; recovery needs a new mission, listed in Future Work.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `mission_id` in this RFC and RFC-0854p-a is the 32-byte `MissionId.mission_hash`                                       | §1, §2                     | Medium: a verifier comparing the wrong identifier rejects valid contexts or binds to the wrong mission                                                                                                                                                                                                                                                         | §2 step 2 compares the context's `mission_id` field to the caller's context; §2 step 5 recomputes it from the genesis preimage. Because `mission_hash` does not bind `network_id`, a mission is identified by `(network_id, mission_id)` (§1).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| The provisioning channel provides availability but is not trusted for integrity                                        | §2 delivery                | High if integrity were assumed: a forged context would install a forged VK authority                                                                                                                                                                                                                                                                           | The context is self-authenticating via the creator signature; the channel is transport only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A verifier with no prior context accepts the first valid creator-signed context                                        | §2 step 7                  | Medium: replay of an older context could reinstall a retired signing key for a fresh node                                                                                                                                                                                                                                                                      | The node SHOULD obtain its first context through the mission admission channel and MUST persist the held context bytes, including `issued_epoch`, across restarts; the arrival source is not an acceptance input, so rollback before any context is accepted is an accepted residual.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A node with no accepted manifest accepts the first manifest with `previous_vk_root = None`                             | §3, §7, RFC-0854p-a §8     | Medium: an older first manifest whose records were later revoked can be replayed to a fresh node and accepted                                                                                                                                                                                                                                                  | The node SHOULD obtain its first manifest through the mission admission channel and MUST persist the canonical bytes of the held current manifest (the manifest carrying `last_accepted.vk_root` and `epoch`) across restarts; manifest acceptance reads the candidate bytes, the provisioned authority, the caller's mission context, the held context bytes including `issued_epoch`, the held chain state (`last_accepted`) and `current_epoch`, a `wanted_vk_root = None` acquisition from a conforming responder reaches a first manifest only for chains of at most 16 predecessors (a malicious responder can return an older first manifest directly), and a deeper chain needs the admission channel. Rollback before any manifest is accepted is an accepted residual inherited from RFC-0854p-a §8 step 7.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A single-key context's `signing_keys[0]` equals `vk_signing_public_key(vk_signing_seed(mission_root_key, mission_id))` | §2 derivation rule         | High: a misderived key lets the wrong signer sign manifests                                                                                                                                                                                                                                                                                                    | The equality is an issuance requirement on the creator; no acceptance step consumes `mission_root_key`, so a stale stored root cannot refuse a valid context. A verifier holding the root MAY compare locally as an advisory check; misprovisioning by the creator is a creator-authority failure.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Multi-key signing keys are independently generated and held                                                            | §5                         | High: keys sharing one seed or host reduce k-of-n to single-key security                                                                                                                                                                                                                                                                                       | The authority set is creator-authorized and keys are distinct (§2 step 3); independent custody is a provisioning obligation, not enforced by bytes.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| A replacement context's new authority publishes a successor manifest chained from `last_accepted`                      | §2 replacement rule        | Medium: the mission has no registry (`NoVerifierWired`); proofs are refused until a successor manifest resolves                                                                                                                                                                                                                                                | The node keeps `last_accepted`, clears the registry, refuses proofs as `NoVerifierWired`, and accepts proofs again only after a new-authority manifest resolves — chained from `last_accepted` when it is `Some`, or with `previous_vk_root = None` when it is `None`; old manifests are not re-resolved under the new authority.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `current_epoch` is shared across an admission decision                                                                 | §5, §7                     | High: nodes could classify revoked/active records differently and split verification                                                                                                                                                                                                                                                                           | RFC-0859 §5.4 and RFC-0854p-a §6 already require a shared epoch; this RFC consumes it without redefining it.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A responder's current manifest is at, or near, the requester's target                                                  | §3, §7                     | Medium: a lagging responder cannot serve the oldest links; a node farther back falls back to out-of-band                                                                                                                                                                                                                                                       | A responder with current `M_c` that has retained every acceptance from `M_{max(0,c−16)}` through `M_c` holds at least `M_{max(0,c−16)} … M_c` and, assuming in-budget replies, its selection and no concurrent gossip advance onto a competing branch, can supply the bytes of a chain `M_k … M_n` (`g = n − k`, fetched `M_{n−1} … M_{k+1}`) when it keeps only the 17-manifest window iff `g <= 17` and `n − 1 <= c <= n + 17 − g`; a responder that retained older manifests beyond the window may serve a set outside that inequality when it still holds every needed manifest. A restart-lost, evicted-and-re-accepted or refused-retention chain serves only manifests actually retained and may serve fewer. Several directly connected responders may each supply part of the chain. `ChainFetchLimit` (or `NonMonotonicEpoch`, or `PreviousRootMismatch` from a duplicate-root alternate whose pending chain starts at a first manifest) is how an acquisition that does not reach the held root or first manifest within its 16-round / 16-candidate budget ends, leaving state unchanged; its causes include `g > 17`, a needed manifest held by no directly connected peer (and supplied by no ordinary gossip), a needed reply dropped by §3's per-peer-link reply limit, and a discarded candidate consuming enough candidate budget that the chain cannot complete; peer selection and reply timing (Class C) also decide whether a needed responder is asked in time. |
| A manifest `vk_root` uniquely names one canonical manifest                                                             | §3, §4, §8                 | Medium: `vk_root` commits to `records` only, so manifests (including manifests for different missions) differing in `version`, `network_id`, `mission_id`, `epoch`, `previous_vk_root` or signatures can share a root; within one mission the differing fields are `version`, `epoch`, `previous_vk_root` and signatures; a responder may return the wrong one | A responder selects only among manifests retained for the request's `(network_id, mission_id)`, narrowed to the format its served mission's provisioned authority requires when it holds one and at least one same-root manifest is in that format, otherwise over all same-root retained manifests, and sends the manifest with the lowest `epoch`, breaking an equal-epoch tie by lexicographically lowest canonical bytes; the requester validates it against the chain in §3 and ends with `VersionContextMismatch`, `PreviousRootMismatch`, `NonMonotonicEpoch` or `ChainFetchLimit` if it cannot connect, or ends the acquisition without accepting `T` when ordinary gossip advanced `last_accepted` onto a competing branch at or above `T.epoch`. Fork resolution otherwise matches RFC-0854p-a §8: the first accepted chain is held and a competing fork is refused as `PreviousRootMismatch`. Arrival order among two individually valid same-root candidates is a Class C selection (§8); once one is chosen its verdict is deterministic.                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `GatewayAdvertisement.vk_roots_root` commits to the gateway's accepted manifest set                                    | §4                         | Medium: a peer could treat a root difference as a fault and issue needless fetch requests                                                                                                                                                                                                                                                                      | Equality/difference is defined over sets; a peer only requests current manifests and always verifies them; a malicious gateway cannot make a node admit a manifest.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Peers share the same mission set when they compare roots                                                               | §4                         | Low: differing mission sets make the roots differ without either being wrong                                                                                                                                                                                                                                                                                   | The comparison is a hint (§4); no rule refuses a gateway or proof on a root mismatch.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| STWO structural validity is sufficient to admit the key's shape, not its cryptographic content                         | §6                         | Medium if misread: a structurally valid but wrong key enters the registry; proof verification then fails or accepts only if backend is broken                                                                                                                                                                                                                  | Admission validates encoding only; RFC-0859 §5.6.1's program equality and backend verification remain mandatory at proof time.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Revocation delivery occurs within the two-epoch SLA for connected nodes                                                | §7                         | Medium: a partitioned node may keep accepting proofs under a revoked key until it receives the manifest                                                                                                                                                                                                                                                        | The SLA is a Class C liveness target; forward-on-accept, retention and fetch are the enforceable mechanisms. The residual is documented in §Security Considerations.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Held context bytes and `last_accepted` survive restarts                                                                | §2, §7                     | Medium: state loss forces re-provisioning or reduces chain-fetch service depth                                                                                                                                                                                                                                                                                 | The node persists the held context bytes (including `issued_epoch`) and, whenever it holds them, the canonical current-manifest bytes (the manifest carrying `last_accepted.vk_root` and `epoch`); for an evicted or refused-retention chain only the `last_accepted` metadata pair and context persist; persisted predecessors are best-effort; a restart that loses them serves only the manifests still held, and because §3 never accepts a manifest at or below `last_accepted.epoch` (and refuses a target at or below the held epoch without a fetch; retained predecessors were accepted when their epoch exceeded the then-held epoch), a lost predecessor stays missing until the chain advances past it or it is supplied out of band; losing the persisted context restarts from no context, and losing the current-manifest bytes while the node holds them means the current manifest cannot be served; either requires admission or out-of-band recovery.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `ProofSystemId` STWO value is `0x0001`                                                                                 | §6                         | Low: the STWO check would apply to the wrong proof system                                                                                                                                                                                                                                                                                                      | RFC-0859 §3.1 allocates STWO as `0x0001`; the check keys on that value.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| A fetch request reaches one responder and elicits at most one reply on the same peer link                              | §3                         | High if false: one cheap request could fan out into replies from every retainer or unbounded responder work                                                                                                                                                                                                                                                    | The request is sent to one directly connected peer with `FLAG_DIRECTED` and `ttl_hops = 1`, is not gossiped and MUST NOT be relayed; the receiving responder processes it once, replies on the same link at most once with `ttl_hops = 1` and a manifest it retains, and enforces a per-peer-link reply limit keyed to the link (not to payload `origin_gateway`); the requester decodes and verifies at most 16 candidates per acquisition and runs at most 16 rounds. Residual: each reply is one bounded retained manifest; a requester can spend its own 16-round bound; no per-node aggregate reply bound across multiple peer links is defined.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Repeated or oscillating gateway advertisements do not cause unbounded current-manifest or chain acquisitions           | §4, §3                     | Medium: a gateway or peer replaying or oscillating advertisements, or replaying an individually valid manifest that fails §8 step 7, could otherwise drive a verifying node to start unlimited acquisitions towards its peers                                                                                                                                  | A node MUST bound current-manifest and chain acquisition starts per served mission and per responder peer link within a locally configured bounded window (Class C): at most one current-manifest start and a configured number of chain-acquisition starts per served mission per window, and a configured number of starts of either kind per peer link per window; a repeated advertisement, root difference or step-7-failing manifest cannot exceed the start bounds, a higher sequence does not lift them, and the bounds decide only when an acquisition starts, never acceptance. Residual: within the window a peer can cause a bounded number of acquisition starts per mission and peer link.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Total retained manifest storage is bounded per node over the served-mission set by a configured mission count          | §1, §7                     | Medium: without a node-wide bound over served missions, accepting chains for many served missions exhausts disk storage                                                                                                                                                                                                                                        | A node MUST configure a finite maximum mission count M (at least 1) of served mission chains and a finite per-node storage cap of at least M × 285_303_639 bytes; the required 17-manifest windows of retained chains are at most M × 285_303_639 bytes, and any older manifests kept count against the configured cap (§7). A non-served mission consumes no slot and triggers no eviction; on overflow the node accounts for the accepted chain first, prunes optional older manifests and evicts whole retained served chains in the order `last_accepted.epoch` lowest (tie: lowest `(network_id, mission_id)` pair) until both the chain count and the byte cap hold, never changing `last_accepted`, `VerifierRegistry` or §4 set `S` membership. Eviction ends retention and responder service for that mission until its chain is retained again.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| A replacement context does not retire a key it retains (same key layout and threshold)                                 | §2, §5                     | Medium: under an unchanged key layout and threshold an old signing key still verifies correctly chained manifests signed under the superseded context; trusting context epoch alone would leave a compromised key live                                                                                                                                         | The manifest preimage binds neither the context nor its `issued_epoch` (stated in §2 and §5); a creator retiring a key MUST remove it from `signing_keys`, because a retained key's `Some` slot still verifies and counts toward `valid`. A threshold raise refuses same-layout manifests whose valid slot count is below the new threshold (`InsufficientSignatures`) and a threshold decrease accepts those meeting the new threshold; a replacement that changes the key count refuses format or slot count (`VersionContextMismatch`, `SignerCountMismatch`), while a same-format, same-count replacement that changes a key value or slot position refuses only a `Some` slot relying on the removed, replaced or moved key (`InvalidSignature`) while unaffected slots keep verifying; under a single-key authority a replacement changing `signing_keys[0]` keeps format `0x0001` and makes an old-key format-`0x0001` manifest fail `InvalidSignature`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A node holding `last_accepted` on one fork cannot follow a successor on another fork                                   | §2, §8                     | Medium: two validly signed chains partition nodes permanently unless an out-of-band state reset discards `last_accepted`                                                                                                                                                                                                                                       | A successor must satisfy `previous_vk_root = last_accepted.vk_root` and `epoch > last_accepted.epoch` (§8 step 7); a successor on another fork is refused `PreviousRootMismatch`. Delivery order decides which fork is accepted first; the partition is documented and is permanent absent an out-of-band reset that discards `last_accepted`; a connecting chain cannot bridge distinct `vk_root`s because a manifest has one `previous_vk_root` and step 7 never re-anchors `last_accepted`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `mission_root_key` is an optional local input that never changes consensus decisions                                   | §2, §8                     | Low: if it were consensus state, nodes without the key would diverge on context acceptance                                                                                                                                                                                                                                                                     | No acceptance step consumes it; a verifier holding it MAY compare a single-key context's key with the derived key locally, and the creator signature is the acceptance authority. Acceptance is therefore identical for nodes with or without a stored root key.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| The version-2 `GatewayAdvertisement` signature covers fields 1–12 as canonical DCS encoding                            | §4                         | High if false: the shipped values-only preimage omits `overlay_endpoints`, so endpoints could be altered without invalidating the signature                                                                                                                                                                                                                    | §4 states the signature is over the canonical DCS encoding of fields 1–12 (field id + value) including `overlay_endpoints` (field 12), explicitly replaces the shipped values-only fields 1–10 preimage, and forbids reusing it; §11 records the RFC-0851 acceptance edit.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| A node holds provisioning and retention state only for missions in its served-mission set                              | §1, §2, §7                 | Medium: if a node served any mission that passed §2, an attacker-created mission could consume a retention slot and trigger eviction of a victim chain                                                                                                                                                                                                         | Mission service is a local operator admission decision (§1); a context or manifest for a non-served mission is at most a stateless check, and no write to `last_accepted`, retained bytes, `VerifierRegistry` or `vk_roots_root` is permitted for it; only served missions are resolved into state, retained, counted or fetched (§7, §3). Residual: an operator that serves an attacker-created mission accepts one slot of its configured capacity and admits that mission's chain into the eviction ordering.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Eviction order cannot be steered by an admitted attacker mission                                                       | §7, §Adversary Analysis    | Low: an admitted mission can keep its chain out of the lowest-`last_accepted.epoch` position by choosing high manifest epochs, so eviction falls on another served chain                                                                                                                                                                                       | Eviction order is deterministic but its input (`last_accepted.epoch`, `(network_id, mission_id)`) is chosen by each mission's signing authority; an admitted attacker mission can steer eviction to the lowest-epoch served chain. The residual is an availability effect controlled only by operator admission and is recorded in §Security Considerations.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

## Security Considerations

- **Forged provisioning.** Accepting a context from an unauthenticated source
  would let an attacker install a signing key that verifies forged manifests.
  §2's procedure checks the creator signature, the RFC-0853 identity binding and
  the RFC-0855 mission hash before returning an authority; failure leaves the
  held context, chain and registry untouched.
- **Stale context replay.** `issued_epoch` ordering rejects older contexts once
  one is held, but a fresh node cannot distinguish an old creator-signed
  context from the latest. A fresh node SHOULD obtain its first context through
  the mission admission channel and MUST persist the held context bytes,
  including `issued_epoch`; the arrival source is not an acceptance input, so
  this residual is accepted and recorded in the Implicit Assumptions Audit.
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
  rounds and 16 manifests per attempt, and the requester decodes and verifies at
  most 16 candidates per acquisition; each candidate is individually verified, and a
  responder cannot fabricate a valid manifest without the signing authority. A
  request is carried to exactly one directly connected peer with `FLAG_DIRECTED`
  and `ttl_hops = 1`, is not gossiped and MUST NOT be relayed; the receiving peer
  MUST process it once, send at most one manifest back on the same link with
  `ttl_hops = 1`, MUST NOT flood it to other peers, and MUST enforce a configured
  per-peer-link reply limit keyed to the receiving link (not to the payload's
  `origin_gateway`), dropping over-limit requests without a reply. Only the
  peer that received the request can reply, so a request cannot fan out to
  other retainers. Unsigned or ill-formed fetch payloads are dropped, and a
  responder's lack of trust is explicit in §3. Residual: one peer link can
  consume at most its per-link reply budget per window, each reply is one
  manifest the responder already retains, and no per-node aggregate reply bound
  across multiple peer links is defined (each peer link is independently
  bounded). No per-link byte cap is defined: one 87-byte request makes its peer link
  request-sent for the acquisition, so up to 16 candidates of 16_782_567 bytes
  each (268_521_072 bytes) can arrive on that link per acquisition within the
  16-candidate decode cap, including unsolicited candidates the responder's
  reply limit does not count; the responder's per-peer-link reply limit bounds
  its own replies.
  Because field 8 (`signatures`) is outside the v2 preimage, an unauthenticated
  relay can flip `Some`/`None` slots of a format-`0x0002` manifest; the altered
  bytes have a different `object_hash` and either fail resolution or, when at
  least `threshold` valid slots still sign fields 1–7, yield the same accepted
  fields. Refusal writes no state, so this is an availability effect only.
- **Advertisement spoofing.** A gateway signature protects `vk_roots_root`, and
  the field is only a comparison hint. A forged advertisement cannot cause a
  manifest to be accepted or a proof to be admitted; it can at most trigger
  current-manifest acquisitions bounded per served mission and per responder
  peer link within a local bounded window and by `MAX_CHAIN_FETCH` per
  acquisition (§4, §3). Repeated or oscillating advertisements cannot exceed
  those start bounds.
- **STWO invalid-key admission.** Structural validation prevents malformed VK
  bytes from entering a resolved registry, but it does not replace the
  backend's proof-time check; a structurally valid key that does not correspond
  to the proof must still be rejected by RFC-0859 §5.6.1/§5.6 verification.
- **Revocation delay and partition.** A node applies a revocation only after it
  holds the manifest that marks `status = 0x01` with `revoked_at_epoch`.
  Forwarding, retention and fetch reduce delay, but during a partition a node
  may accept proofs under a key revoked elsewhere. The non-retroactive rule of
  RFC-0854p-a §7 and RFC-0853 §12 still applies once the manifest arrives.
- **Superseded-context residual.** The manifest signing preimage binds neither
  `VkSigningContext` nor its `issued_epoch`. Under an unchanged key layout and
  threshold, a correctly chained manifest signed with a retained key still
  verifies at §8 step 3; raising `threshold` refuses same-layout manifests
  whose valid slot count is below the new threshold (`InsufficientSignatures`)
  and lowering `threshold` accepts those meeting the new one; a replacement
  that changes the key count refuses `VersionContextMismatch` or
  `SignerCountMismatch`; a same-format, same-count replacement that changes a
  key value or slot position under format `0x0002` fails only the `Some` slot
  relying on the changed key (`InvalidSignature`) while unaffected slots keep
  verifying, and under a single-key authority a replacement changing
  `signing_keys[0]` keeps format `0x0001` and makes an old-key format-`0x0001`
  manifest fail `InvalidSignature`. A creator retiring a key MUST remove it from
  `signing_keys`: only removal denies the key's signature in accepted
  manifests; a `threshold` raise above the retained compromised count only
  makes the retained keys alone insufficient, and the context epoch alone does
  not retire a key (§2, §5).
- **Attacker-created missions and eviction.** Mission service is a local
  admission decision (§1): a node retains and counts only missions in its
  served-mission set, and a context or manifest for any other mission is at
  most a stateless check that writes no `last_accepted`, `VerifierRegistry`,
  retained bytes or `vk_roots_root`. An attacker cannot consume a retention slot or trigger eviction of a
  victim chain without the node's operator admitting the attacker's mission; a
  node that retains bytes for an unserved mission would reintroduce that abuse
  surface. An admitted mission's chain occupies a retention slot and enters the
  eviction ordering; because a mission's signing authority chooses its manifest
  epochs, an admitted attacker can keep its chain from being the lowest-epoch
  one and cause eviction of the lowest-epoch served chain — an availability
  residual bounded only by operator admission, not a safety failure.
- **Determinism violations.** None are introduced: every manifest acceptance
  decision is a function of canonical bytes, the provisioned authority, the
  caller's mission context, the held context bytes (including the held
  context's `issued_epoch`), the held chain state (`last_accepted`) and the
  shared `current_epoch`, and context acceptance of the candidate context
  bytes, the caller's mission context and the held context bytes; network
  timing affects only which manifests and which fork are held, never the
  verdict for a fixed held chain.
- **Storage exhaustion via retention.** The retention window is up to 17
  manifests per served mission (current plus up to 16 predecessors) and each
  manifest is bounded at 16_782_567 bytes, so the per-mission window is at most
  17 × 16_782_567 = 285_303_639 bytes. `VerifierRegistry` entries (at most one
  entry per allocated `ProofSystemId` per served mission with a resolved
  manifest — eight ids, `0x0001–0x0008`, in this revision and an extensible
  `ProofSystemId` space beyond it (RFC-0854p-a §2) — each entry holding up to
  262_144 bytes of `verification_key` plus the shipped `VerifierEntry`
  metadata: `proof_system: ProofSystemId`, the `Vec<u8>` length prefix,
  `registered_at: u64`, `expires_at: Option<u64>` and an
  `Option<Arc<dyn PceBackend>>` handle; registry storage is therefore
  `n_alloc × 262_144` key bytes plus that per-entry metadata per such mission,
  where `n_alloc` is the number of allocated proof-system ids a resolved
  manifest serves, not a fixed 8) sit outside both
  `M × 285_303_639` and the manifest retention cap and are not counted by
  them; eviction does not clear a registry, so registry storage scales with
  served missions that resolved a manifest, not with `M`. Retention is also
  bounded per node over the served-mission set: a node MUST configure a finite
  maximum mission count `M` (at least 1) of served mission chains whose bytes
  it retains, so the required windows of retained chains occupy at most
  `M × 285_303_639` bytes, and MUST keep total retained bytes within a
  configured finite storage cap of at least `M × 285_303_639` bytes; a
  non-served mission consumes no slot and triggers no eviction (§1, §7). Older
  manifests beyond the window MAY be kept only within that configured cap. On
  overflow the node first prunes optional older manifests beyond a chain's
  17-manifest window and then deterministically evicts whole retained served
  chains in the order `last_accepted.epoch` lowest (tie: lowest `(network_id, mission_id)` pair)
  — after accounting for the chain being accepted, which is never an eviction
  candidate — until both the chain-count bound (at most `M` retained chains)
  and the byte cap hold, leaving every mission's `last_accepted`,
  `VerifierRegistry` and §4 set membership unchanged; eviction ends the
  retention and answer obligations for that chain until it is retained again.

## Adversary Analysis

### Decision Table

| Decision                                                                                                                                                                         | Q1 Beneficiary                                                                                                                         | Q2 Cost to Attacker                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Q3 Gain if Successful                                                                                                                                          | Q4 Defense (cost to legit op)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Q5 Residual Risk                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Accept a signing context only with a creator signature and genesis binding                                                                                                       | A party impersonating the mission creator seeking arbitrary signing authority                                                          | Obtaining the creator private key and producing one valid Ed25519 signature over a matching mission-hash binding and identity derivation                                                                                                                                                                                                                                                                                                                                                               | Install a VK signing key that verifies forged proofs                                                                                                           | Creator signature, RFC-0853 identity derivation, mission-hash recomputation before any authority is returned (§2); one Ed25519 verify plus two BLAKE3 digests per context                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Acceptable: a compromised creator key is total authority by design; recovery is a new mission                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Reject a context whose `issued_epoch` does not increase                                                                                                                          | A peer replaying an old creator-signed context to reinstate a retired key or to roll a held node to an intermediate context            | Possessing an older creator-signed context is free; a creator-signed context with `issued_epoch` above the held epoch is accepted, including an intermediate `j` (`held < j < latest`) that re-authorizes a key retired in `latest`                                                                                                                                                                                                                                                                    | Restore a key the mission replaced, or roll a held node forward to an intermediate context                                                                     | Strictly increasing `issued_epoch`; identical bytes only for an equal-epoch replay; full per-context cost of steps 1–6 (decode, creator Ed25519 verify, mission-hash recomputation) plus one `issued_epoch` comparison at step 7 (§2)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Residual: a node with no prior context cannot detect a stale first context, and a node holding `k` accepts an intermediate creator-signed `j` (`k < j < latest`) until `latest` arrives; only the highest published context retires a key (mitigated by admission-channel sourcing, which is not an acceptance input, and persistence of the held context bytes including `issued_epoch`, which is read at §2 step 7)                                                                                                                   |
| Accept a manifest with `previous_vk_root = None` as a fresh node's first manifest                                                                                                | An attacker replaying an older first manifest whose records were later revoked                                                         | An authority-signed old first manifest is free to replay; the attacker needs an authority-signed first manifest that predates a revocation and a node with no accepted manifest                                                                                                                                                                                                                                                                                                                        | Re-establish a revoked verification key on a fresh node                                                                                                        | Fresh node SHOULD obtain its first manifest through the mission admission channel and MUST persist the canonical bytes of the held current manifest (the manifest carrying `last_accepted.vk_root` and `epoch`); a `wanted_vk_root = None` acquisition from a conforming responder reaches a first manifest only for chains of at most 16 predecessors; a malicious responder can return an older first manifest directly (§7, §3)                                                                                                                                                                                                                                                                                                                                                                                     | Residual: replay of an older authority-signed first manifest to a fresh node is accepted; the arrival source is not an acceptance input; inherited from RFC-0854p-a §8 step 7                                                                                                                                                                                                                                                                                                                                                           |
| Require `threshold` distinct authorized signatures for format `0x0002`                                                                                                           | A holder of fewer than `threshold` signing keys trying to forge a manifest                                                             | Compromising `threshold` independent signer keys, or obtaining `threshold` colluding signers                                                                                                                                                                                                                                                                                                                                                                                                           | Forge a manifest that installs arbitrary verification keys                                                                                                     | Fixed one-slot-per-key layout, distinct sorted keys, per-slot verify, invalid `Some` slot refuses as `InvalidSignature`, count ≥ `threshold` (§5); up to 16 Ed25519 verifies                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Acceptable: below `threshold` cannot forge; at `threshold` the authority is compromised by definition                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Fetch one manifest per request over a single peer link under a per-peer reply limit, with 16 rounds and 16 decoded candidates per acquisition counted on request-sent peer links | A peer sending malformed or unsolicited fetch candidates or replies to induce work on a verifying node                                 | One 87-byte request to a served mission's peer link makes that link request-sent for the acquisition and can elicit up to 16 candidates of 16_782_567 bytes each (16 × 16_782_567 = 268_521_072 bytes) on that same link within the 16-candidate decode cap (the responder's own replies are limited by its per-peer-link reply budget); invalid candidates on request-sent peer links cost the attacker one signed `GossipObject` each; eliciting an accepted candidate requires authority signatures | Consume up to the per-peer-link reply limit and the 16-candidate decode budget on a request-sent link, or drive a valid chain acquisition to `ChainFetchLimit` | 16-round cap, 16 decoded candidates per acquisition counted only on peer links the acquisition sent requests to, acquisition starts (current-manifest and chain) bounded per served mission and per peer link per local window, per-manifest size cap, individual validity check (each candidate costs the requester at most one decode, up to 16 signature verifies for format 0x0002 or one for 0x0001, one `vk_root` recomputation over its records and a STWO structural scan, all within the 16-candidate cap), state left as §10 specifies (accepted manifests remain; a valid reply failing step 7 starts a separate chain acquisition); single-peer non-relayed request and reply with `ttl_hops = 1`, `FLAG_DIRECTED`, and a per-peer-link reply limit keyed to the receiving link, not `origin_gateway` (§3) | Residual: on the responder side, one peer link can consume at most its per-link reply budget per window, and each reply is one manifest the responder already retains, with no per-node aggregate reply bound across multiple peer links; on the requester side, a request-sent peer link can deliver up to 16 decoded candidates per acquisition (at most 16 × 16_782_567 = 268_521_072 bytes, with no per-link byte cap), including unsolicited non-retained candidates, bounded only by the acquisition's 16-candidate decode budget |
| Advertise `vk_roots_root` as a signed set commitment                                                                                                                             | A gateway misreporting its held key roots                                                                                              | To mislead comparison the attacker must control a gateway signing key and sign its own advertisement; a false root costs one Ed25519 signature and cannot forge another gateway's signature                                                                                                                                                                                                                                                                                                            | Issue bounded fetch requests; the root is only a comparison hint and no manifest or proof is admitted from it                                                  | Root is a hint only; manifests are verified by §8 resolution; no proof or manifest is admitted from a GADV; a root difference triggers at most `MAX_CHAIN_FETCH` current-manifest requests per acquisition, and acquisition starts are bounded per served mission and per peer link per local window (§4, §3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Acceptable: a false advertisement triggers at most a bounded number of acquisition starts within the rate window, each bounded by `MAX_CHAIN_FETCH`; a peer cannot admit a manifest from it                                                                                                                                                                                                                                                                                                                                             |
| Validate STWO keys structurally at manifest admission                                                                                                                            | A manifest publisher holding signing authority and supplying malformed STWO key bytes                                                  | The malformed key must be carried in a manifest that already passes authority signature checks; crafting malformed key bytes alone is never admitted                                                                                                                                                                                                                                                                                                                                                   | Put an unparseable or oversized key in the registry                                                                                                            | RFC-0859 §5.6.1 shape check over every STWO record at step 6, bounded length and count (§6); linear scan ≤ 262_144 bytes per record                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Acceptable: structural validity is not cryptographic legitimacy; the backend verifies proofs at proof time                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Retain up to 16 predecessors and forward accepted manifests                                                                                                                      | An attacker with a compromised signing authority or a peer withholding a manifest to keep a lagging node using a revoked key           | Withholding a manifest costs controlling every connected path to the node and every responder that retains it; inducing eviction by filling retention is covered by the retention-bound row                                                                                                                                                                                                                                                                                                            | Keep using a revoked key on a lagging node                                                                                                                     | Forward-on-accept, retention depth 16, fetch path, two-epoch SLA as a liveness target (§7); each accepted manifest is forwarded once on acceptance                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | Residual: partition or all-peer withholding delays revocation; no deterministic guarantee                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Accept a replacement context only with a higher `issued_epoch` and clear the registry                                                                                            | An attacker holding the creator private key seeking to install its own key set                                                         | Producing a replacement needs the creator private key and a valid mission binding; one signed context applies to every node                                                                                                                                                                                                                                                                                                                                                                            | Force a registry gap (`NoVerifierWired`) or install an attacker key set                                                                                        | Creator signature, identity binding and mission-hash check (§2); `last_accepted` kept as chain anchor; registry cleared; proofs refuse `NoVerifierWired` until a new-authority manifest chained from `last_accepted` resolves (§2); each node pays one Ed25519 verify plus two BLAKE3 digests per context                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Residual: a creator-key compromise is total authority; a replacement retaining a compromised key under the same key layout and threshold does not retire it (see next row)                                                                                                                                                                                                                                                                                                                                                              |
| Accept manifests signed by any retained authorized key until the creator removes it from `signing_keys`                                                                          | A holder of a compromised or retired signing key trying to keep signing accepted manifests under an unchanged key layout and threshold | Before the creator acts, the holder already has the retained key at zero additional cost; after the required removal the removed key no longer verifies and the attacker must compromise `threshold` authorized keys in total (a raised `threshold` short of removal needs the additional keys to reach it, but the retained key still counts toward `valid`)                                                                                                                                          | Keep signing correctly chained accepted manifests under the same key layout and threshold                                                                      | The manifest preimage does not bind the context, so the protocol cannot refuse a correctly chained same-layout manifest signed by a retained key whose valid slot count meets the threshold; §2 and §5 require removing the key from `signing_keys`; a `threshold` raise refuses only manifests below the new threshold while a retained key's slot still counts toward `valid`, while changing the key count or slot count refuses format or count, changing a key value or slot position under format `0x0002` refuses only a `Some` slot relying on the changed key, and changing `signing_keys[0]` under a single-key authority keeps format `0x0001` so an old-key manifest fails `InvalidSignature`                                                                                                              | Residual: a replacement that only bumps `issued_epoch` leaves the retained key live; a threshold raise refuses only manifests below the new threshold and does not retire the key; this is documented and requires correct provisioning                                                                                                                                                                                                                                                                                                 |
| Bound total retained manifest storage per node over the served-mission set with deterministic eviction                                                                           | An attacker whose mission the operator admitted, trying to push a victim served chain out of the retained window                       | The attacker must first get the node to serve its mission (operator admission) and hold an authority-signed manifest for it; once admitted, the attacker can occupy a slot and, by choosing its manifests' epochs, steer deterministic eviction onto the lowest-epoch served chain — ordering is deterministic, not attack-independent                                                                                                                                                                 | Force eviction of the lowest-`last_accepted.epoch` served chain within the configured cap, or push that chain out of the retained window                       | Finite configured maximum mission count M (at least 1) over the served-mission set and a finite configured storage cap ≥ M × 285_303_639 bytes; required windows ≤ M × 285_303_639 bytes owned by the cap; account for the accepted chain first, prune optional older manifests and evict the served chain with lowest `last_accepted.epoch` (tie: lowest `(network_id, mission_id)` pair) until both the chain count and the byte cap hold; eviction never changes `last_accepted`, `VerifierRegistry` or §4 set membership (§7)                                                                                                                                                                                                                                                                                      | Residual: eviction ends retention and responder service for the evicted served mission until its chain is retained again; an admitted attacker mission can target the lowest-epoch chain (availability effect, not a safety failure)                                                                                                                                                                                                                                                                                                    |
| Admit a mission into the local served-mission set                                                                                                                                | An attacker creating cheap missions to consume retention slots or trigger eviction                                                     | Creating a mission costs a creator signature and genesis fields, but occupying a retention slot requires the node operator to admit the mission to the served-mission set                                                                                                                                                                                                                                                                                                                              | Occupy a retention slot or trigger eviction of a victim chain                                                                                                  | Local operator admission decision (§1); non-served missions are stateless checks and consume no slot, no eviction and no fetch service (§7, §3)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | Residual: an operator that serves an attacker-created mission accepts one slot of its configured capacity and that mission's chain in the eviction ordering                                                                                                                                                                                                                                                                                                                                                                             |
| Refuse a successor whose predecessor is not `last_accepted` or whose epoch does not increase                                                                                     | A signing authority publishing divergent manifests, or a peer replaying an old one                                                     | Replaying an existing authority-signed manifest needs no new authority signature (one public signed manifest), but each resend is a fresh `GossipObject` whose sender signature (RFC-0852 §5) costs one Ed25519 signature after identical-`object_hash` deduplication; publishing a new diverging successor requires the `mission_root_key` holder's signature (single-key) or signatures from at least `threshold` authorized keys (multi-key)                                                        | Cause an honest divergent-fork partition                                                                                                                       | `previous_vk_root` equality plus strictly increasing `epoch` (§8 step 7), which refuses replay of a superseded manifest; delivery order fixes the held fork; full per-candidate cost of steps 1–6 (decode, up to 16 Ed25519 verifies for format `0x0002` or one for `0x0001`, `vk_root` recomputation and §6 STWO scan) plus one comparison at step 7                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | Residual: a signing authority can honestly publish two divergent manifests, and a fresh authority-signed successor manifest may reintroduce an earlier key set under a new epoch (step 7 refuses replay of a superseded manifest, not an authority-signed successor); nodes on different forks stay partitioned permanently unless an out-of-band state reset discards `last_accepted` (a connecting chain cannot bridge distinct `vk_root`s) (§8)                                                                                      |
| Withhold more than `n − threshold` signing keys                                                                                                                                  | A withheld signer or an attacker controlling keys trying to stop publication                                                           | Controlling more than `n − threshold` keys or their operators; the withheld keys are a provisioning choice recorded in the context                                                                                                                                                                                                                                                                                                                                                                     | Stall new manifests (liveness), not forge one (safety)                                                                                                         | Safety needs fewer than `threshold` compromised keys; liveness holds while at most `n − threshold` keys are withheld; creator picks `threshold` and independent custody (§5)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | Residual: more than `n − threshold` withheld keys stop new manifests; no deterministic liveness guarantee under key withholding                                                                                                                                                                                                                                                                                                                                                                                                         |

## Compatibility

Per `docs/BLUEPRINT.md` (Compatibility) the tree is pre-production: these are
clean breaks, not compatibility windows.

- **No fleet migration.** None of the types, object types or fields exists in
  the tree; nothing is dual-written and no retired-key window is introduced.
- **RFC-0854p-a.** Format `0x0001` remains valid for single-key authorities
  with its signature step unchanged; §6's STWO structural validation applies to
  both `0x0001` and `0x0002`; `0x0002` is additive for multi-key authorities.
  Resolution's input becomes `ProvisionedVkAuthority`, with the single-key
  authority reproducing the old `vk_signing_public_key` input exactly. The DGP
  manifest payload bound becomes the larger of the two format maxima, while a
  format-`0x0001` decode still refuses input longer than `16_781_587` bytes
  (§5).
- **RFC-0851.** On acceptance `GatewayAdvertisement` gains `vk_roots_root` and
  moves to `version = 2`; version-1 advertisements are refused. This follows
  RFC-0851 §9's existing sequence-monotonic advertisement ordering.
- **RFC-0852.** On acceptance `VkManifestFetch = 0x000A` is recorded and the
  reserved range narrows to `0x000B-0xFFFF`; the existing `0x0009` manifest
  carrier is unchanged, and `VkManifestFetch` plus its reply are exempt from
  §10 multi-carrier amplification (one peer link only).
- **RFC-0854.** On acceptance its §8 derivation sentence is qualified to a
  single-key authority; a multi-key authority's keys are independently
  generated and creator-authorized, and the rest of RFC-0854 is unchanged.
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
`vk_version = 1`, `status = 0x00`, `valid_from_epoch = 0`,
`valid_until_epoch = Some(100)`, `revoked_at_epoch = None`) carrying the 52-byte
conformant key of §STWO Verification-Key Vector, and record 2 is the RiscZero
record of RFC-0854p-a §Test Vectors (`proof_system_id = 0x0002`,
`vk_version = 1`, `status = 0x00`, `valid_from_epoch = 0`,
`valid_until_epoch = None`, `revoked_at_epoch = None`, key `0xDD, 0xEE`).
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

Three entries sorted by `mission_id`: `([0x11; 32], [0xAA; 32])`,
`([0x22; 32], [0xBB; 32])` and `([0x33; 32], [0xCC; 32])`. With `n = 3` the
split is `k = 2`, so `vk_roots_root = internal(internal(leaf 1, leaf 2), leaf 3)`;
an odd-leaf-duplicating tree would produce a different root.

| Item            | Value                                                              |
| --------------- | ------------------------------------------------------------------ |
| Leaf 1          | `c5c45698352fa32721e6b3bf20d719b179487263fe9be16d808657f26506d5d7` |
| Leaf 2          | `7ac8c2f0959418487f5bd5b6770ef2e3b6343089ef49776603a420b99c1eda01` |
| Leaf 3          | `1449c82e6c275f7311544046133ee434ba2bcb5e8683a04422556ad309faf4ea` |
| `vk_roots_root` | `f781e7737bffdb9e8fcf458e90ab102740dfc6c3367406f75efe74d43eb19d2e` |

### Gateway Advertisement v2 Vector

Signed preimage = DCS struct fields 1–12 (`signature` field 13 excluded) with
field 12 encoded as in §4. Values: `version = 0x0002`,
`gateway_id = [0x01; 32]`, `network_id = 1`, `sequence = 2`,
`logical_timestamp = 1000`, `gateway_class = 0x0001`,
`capabilities_root = [0x0A; 32]`, `transport_root = [0x0B; 32]`,
`route_root = [0x0C; 32]`, `trust_root = [0x0D; 32]`,
`vk_roots_root = [0x0E; 32]`. `overlay_endpoints` is supplied as
`(0x0002, [0x22; 32], priority 1, bandwidth_class 5, flags 4)` then
`(0x0001, [0x11; 32], priority 2, bandwidth_class 3, flags 1)`, and encoded in
the canonical order `(0x0001, [0x11; 32], …)` then
`(0x0002, [0x22; 32], …)`.

| Item                      | Value                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Preimage length           | 400 bytes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Preimage (hex)            | `00000001000200000002010101010101010101010101010101010101010101010101010101010101010100000003000000010000000400000000000000020000000500000000000003e8000000060001000000070a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a000000080b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b000000090c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0000000a0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0000000b0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0000000c00000002000000010001000000021111111111111111111111111111111111111111111111111111111111111111000000030002000000040003000000050000000000000001000000010002000000022222222222222222222222222222222222222222222222222222222222222222000000030001000000040005000000050000000000000004` |
| Preimage BLAKE3           | `55e1cd86296f8ecc9b2bfd060a2d18d94193773a75686ef685ec4d9cf818899b`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Signer seed               | `[0x33; 32]`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Signer Ed25519 public key | `17cb79fb2b4120f2b1ec65e4198d6e08b28e813feb01e4a400839b85e18080ce`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Signature (64 bytes, hex) | `a25709a2ba5b2cb3755b4d3e1a3fb4e2d2d278b30fdb6bfc67c91d1542b6190c0b4dd95ff7f2b2f7c2ba628b9c94fb360edacb3ed00bff9e4898ce345e17120c`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

The signature verifies under the stated Ed25519 public key over the 400-byte
preimage. The two endpoints differ in `transport_type`, so the vector pins the
primary ordering; the five-field tie-break is stated in §4 and exercised by
the refusal vectors, not by this vector. The vector fixes
`gateway_id` as `[0x01; 32]`; how a deployment derives `gateway_id` is
RFC-0850 §3.2's identity rule and is unchanged here.

### Refusal Vectors

| Case                                                                                                               | Input                                                                                                | Expected                                                                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Context `version = 0x0002`                                                                                         | Any well-formed context bytes with field 1 = 2                                                       | `InvalidContextVersion(2)`                                                                                                                                                               |
| Context with `creator_peer_id` not the RFC-0853 derivation of `creator_public_key`                                 | Valid signature but mismatched binding                                                               | `InvalidGenesisBinding`                                                                                                                                                                  |
| Context with recomputed `mission_hash` not equal to `mission_id`                                                   | One genesis setting changed                                                                          | `InvalidGenesisBinding`                                                                                                                                                                  |
| Context with a valid creator signature over a different mission's fields                                           | `network_id` or `mission_id` differs from the caller's                                               | `ContextMissionMismatch`                                                                                                                                                                 |
| Context signed by a non-creator key                                                                                | Signature does not verify under `creator_public_key`                                                 | `InvalidContextSignature`                                                                                                                                                                |
| Context with empty `signing_keys`                                                                                  | `count = 0`                                                                                          | `Malformed`                                                                                                                                                                              |
| Context with 17 signing keys                                                                                       | `count = 17` in field 17 (checked before the length bound)                                           | `TooManySigners { actual: 17, limit: 16 }`                                                                                                                                               |
| Context with a duplicate signing key                                                                               | Same key value twice                                                                                 | `DuplicateSigner`                                                                                                                                                                        |
| Context with unsorted distinct signing keys                                                                        | `k[0] > k[1]`                                                                                        | `UnsortedSigners`                                                                                                                                                                        |
| Context with `threshold = 0` or `threshold > signing_keys.len()`                                                   | One threshold rule broken                                                                            | `InvalidThreshold { threshold, signer_count }`                                                                                                                                           |
| Single-key context whose `signing_keys[0]` differs from the caller's derived key                                   | Caller supplies a stale or superseded `mission_root_key`; `held` is `None` or a lower `issued_epoch` | Accepted on the creator signature; the local derived-key comparison is advisory and is not an acceptance refusal                                                                         |
| Replacement context with `issued_epoch` lower than the held context's                                              | `held.issued_epoch = 7`, candidate `issued_epoch = 6`                                                | `ContextEpochNotIncreasing { held: 7, actual: 6 }`                                                                                                                                       |
| Replacement context accepted with a higher `issued_epoch`                                                          | Held authority A, registry R, `last_accepted = M`; new authority B                                   | New authority B installed; registry cleared; `last_accepted` remains `M`; proofs refuse `NoVerifierWired` until a B-signed manifest chained from `M` resolves                            |
| Format-`0x0001` manifest under a multi-key authority, or format-`0x0002` under a single-key authority              | Valid signature layout for another kind                                                              | `VersionContextMismatch { manifest_version }`                                                                                                                                            |
| Single-key replacement changing `signing_keys[0]`                                                                  | Old-key format-`0x0001` manifest under the new single-key authority                                  | `InvalidSignature` at §8 step 3 (a format-`0x0001` manifest has no `Some` slot)                                                                                                          |
| Format-`0x0002` manifest with a slot count different from `signing_keys.len()`                                     | Two signing keys, one slot                                                                           | `SignerCountMismatch { expected: 2, actual: 1 }`                                                                                                                                         |
| Format-`0x0002` manifest with only one valid slot when `threshold = 2`                                             | One `Some` and one `None` slot                                                                       | `InsufficientSignatures { valid: 1, threshold: 2 }`                                                                                                                                      |
| Format-`0x0002` manifest where a `Some` slot is signed by the key of another slot                                  | Slot 0 holds slot 1's signature                                                                      | `InvalidSignature`                                                                                                                                                                       |
| STWO record with `trace_variant = 3`                                                                               | Struct field 2 = 3                                                                                   | `InvalidStwoVerificationKey { vk_version }`                                                                                                                                              |
| STWO record with `program` count 0, an in-bound key whose count claims 8192, or trailing bytes                     | Struct field 3 breaks the §6 bounds                                                                  | `InvalidStwoVerificationKey { vk_version }`                                                                                                                                              |
| STWO record with the full 262_164-byte encoding for count 8192                                                     | Exceeds the key-size bound before §6 runs                                                            | `VerificationKeyTooLarge { actual: 262_164, limit: 262_144 }`                                                                                                                            |
| Chain acquisition for a target whose `previous_vk_root == held.vk_root` but `epoch <= held.epoch`                  | §8 step 7 failed with `NonMonotonicEpoch`                                                            | `NonMonotonicEpoch`; no fetch sent                                                                                                                                                       |
| Chain acquisition needing more than 16 predecessor manifests                                                       | 18-link gap from the held root (17 predecessors)                                                     | `ChainFetchLimit { limit: 16 }`; state unchanged                                                                                                                                         |
| Fetch reply whose `vk_root` does not equal the requested root                                                      | `wanted = Some(A)`, reply has `vk_root = B`                                                          | Candidate discarded; no state change                                                                                                                                                     |
| Responder retains two manifests sharing the requested `vk_root`                                                    | Same `vk_root`, different `epoch`                                                                    | Responder sends the lowest-`epoch` match (lowest canonical bytes on an equal-epoch tie); the requester applies §3 round checks, so the outcome depends on the alternate manifest's chain |
| Gateway advertisement v2 whose `overlay_endpoints` are not strictly ascending in the five-field order              | `(0x0002, …)` listed before `(0x0001, …)`, or two endpoints equal in all five fields                 | Refused as malformed advertisement; the verifier checks received field bytes and does not sort or re-encode them                                                                         |
| Gateway advertisement v2 whose endpoints tie on `(transport_type, endpoint_hash)` and differ only in a later field | Same first two fields, descending `priority` vs ascending `priority`                                 | Descending `priority` is refused as malformed; ascending is accepted; the GADV v2 vector pins the primary `transport_type` order and the tie-break is stated in §4                       |
| Gateway advertisement with `version = 1` after acceptance                                                          | Version-1 GADV bytes                                                                                 | Refused as malformed advertisement                                                                                                                                                       |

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

- [x] Add `VkSigningContext`, `ProvisionedVkAuthority`, `VkContextError` and the
      §2 decode/validation procedure to `dot/pce`; acceptance consumes no
      `mission_root_key` and a local derived-key comparison is advisory only
- [x] Extend `resolve_vk_manifest` to take `ProvisionedVkAuthority` while keeping
      single-key format-`0x0001` behavior identical
- [x] Add the §Provisioning Context Vector regression test (372-byte hex,
      signature and BLAKE3 values) and the stale-root-key acceptance vector

### Phase 2: Threshold Manifest and STWO Admission

- [x] Add format-`0x0002` `VkThresholdManifest` codec, the `v2` signing
      preimage, slot verification and `VersionContextMismatch` /
      `SignerCountMismatch` / `InsufficientSignatures` refusals
- [x] Extend RFC-0854p-a §8 step 6 with §6's STWO structural validation and
      `InvalidStwoVerificationKey`
- [x] Add the threshold manifest, STWO boundary and refusal vector tests
- [x] Update the shipped tests in `dot/pce/vk.rs` that resolve non-conformant
      STWO keys to a conformant key or to expect `InvalidStwoVerificationKey`
      (`resolve_success_chain_and_epoch_boundary`,
      `failed_resolution_leaves_caller_registry_and_last_accepted_untouched`,
      `revocation_vectors`, `rotation_boundary_at_epoch_e`);
      `resolve_refusals_and_context_checks` refuses before step 6 and needs no
      change

### Phase 3: Chain Fetch and Retention

- [x] Add `GossipObjectType::VkManifestFetch = 0x000A` and
      `VkManifestFetch` codec
- [x] Add `acquire_manifest_chain` with the §3 bound (16 rounds, at most 16
      decoded candidates per acquisition), state rules and `ChainFetchLimit`
- [x] Add the responder obligations (single-peer non-relayed carrier with
      `FLAG_DIRECTED` and `ttl_hops = 1`, reply on the same peer link, at most one
      manifest per request, configured per-peer-link reply limit keyed to the
      link), the served-mission set gate, and raise the `VkManifest = 0x0009`
      payload bound to `16_782_567` (§5)
- [x] Add the recent-16 retention and forward-on-accept rules, the configured
      per-node served-mission count bound and deterministic eviction (§7)

### Phase 4: Gateway Advertisement

- [x] Add `vk_roots_root` to `GatewayAdvertisement`, bump the advertisement
      version to 2, and sign the canonical DCS encoding of fields 1–12 (field id +
      value, including `overlay_endpoints`), replacing the shipped values-only
      fields 1–10 preimage
- [x] Add `vk_roots_root` computation and the §4 vector test

### Phase 5: Acceptance Edits

- [x] Apply §11 to RFC-0854p-a, RFC-0851, RFC-0852 and RFC-0854 on acceptance (applied 2026-12-26)
- [x] Update architecture pins and ship the implementation missions (2026-12-26)

## Key Files to Modify

| File                                                             | Change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `crates/octo-network/src/dot/pce/vk.rs`                          | `VkSigningContext`, `ProvisionedVkAuthority`, `VkContextError`, `VkThresholdManifest`, STWO validation, `VkError` extensions, logic per `VkSigningContext` (or a new sibling module `vk_context.rs`); update `MAX_VK_MANIFEST_LEN` (`:22`) from `16_781_587` to `16_782_567`, with the format-`0x0001` decode path still refusing input longer than `16_781_587` (§5), and update the `VkManifest.version` doc comment (`:267`) from `MUST be 1` to describe the `0x0001`/`0x0002` formats |
| `crates/octo-network/src/dot/pce/mod.rs`                         | Re-export the new types, error variants and constants                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `crates/octo-network/src/dgp/object.rs`                          | Add `GossipObjectType::VkManifestFetch = 0x000A` and `GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH`; update the `VkManifest = 0x0009` comment bound (`:21-22`) from `16_781_587` to `16_782_567` as the shared payload bound, keeping the format-`0x0001` decode bound at `16_781_587` (§5)                                                                                                                                                                                                        |
| `crates/octo-network/src/gdp/advertisement.rs`                   | Add `vk_roots_root`, version-2 layout and signing bytes including the field                                                                                                                                                                                                                                                                                                                                                                                                                |
| `crates/octo-network/src/gdp/` (new or existing helper)          | `vk_roots_root` computation over the gateway's sorted accepted manifest set                                                                                                                                                                                                                                                                                                                                                                                                                |
| `rfcs/accepted/networking/0854p-a-verification-key-lifecycle.md` | §11 acceptance edits (version `0x0001`/`0x0002`, manifest bound, provisioning input, step 3/6, recovery, Future Work)                                                                                                                                                                                                                                                                                                                                                                      |
| `rfcs/accepted/networking/0851-gateway-discovery-protocol.md`    | §11 acceptance edits (`GatewayAdvertisement` field, version 2, test vector, root algorithm exclusion)                                                                                                                                                                                                                                                                                                                                                                                      |
| `rfcs/draft/networking/0852-deterministic-gossip-protocol.md`    | §11 acceptance edits (`VkManifestFetch = 0x000A`, reserved range, payload table row, one-link exemption from §10 multi-carrier)                                                                                                                                                                                                                                                                                                                                                            |
| `rfcs/accepted/networking/0854-deterministic-proof-substrate.md` | §11 acceptance edit (qualify §8 VK signing-key derivation to a single-key authority)                                                                                                                                                                                                                                                                                                                                                                                                       |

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

| Version | Date       | Changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0.1.0   | 2026-12-25 | **Initial draft — RFC-0854p-a follow-on amendment.** Adds the creator-signed `VkSigningContext` provisioning path and `ProvisionedVkAuthority` (§2), `VkManifestFetch = 0x000A` bounded chain fetch (§3), `vk_roots_root` in the version-2 GDP `GatewayAdvertisement` (§4), format-`0x0002` k-of-n threshold manifests (§5), RFC-0859 §5.6.1 STWO structural validation at admission (§6), retention/forwarding and the two-epoch revocation SLA target (§7), determinism and execution classes (§8–§9), extended `VkError`/`VkContextError` (§10), the superseded/extended RFC sentence table to apply on acceptance (§11), and independently computed context, threshold-manifest, STWO, fetch, root, gateway-advertisement and refusal vectors. Every item is specified and not shipped; no existing RFC or code path is edited by this draft.                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| 0.2.0   | 2026-12-26 | **Promoted from Draft to Accepted — Ratified v0.2.0.** Phases 1–4 implemented in `crates/octo-network` (`VkSigningContext`/`ProvisionedVkAuthority`, format-`0x0002` threshold manifest and STWO admission, `VkManifestFetch = 0x000A` codec with chain-acquisition driver and retention, and the version-2 `GatewayAdvertisement` with `vk_roots_root`). The §11 acceptance edits are applied to RFC-0854p-a, RFC-0851, RFC-0852 and RFC-0854 on acceptance. **No wire shape, derivation label or test vector in this RFC changed** — this revision records the status change, the acceptance edits and the implementation status.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 0.2.1   | 2026-12-26 | **Amendment — closes the deferred round-14 findings without a new review round.** Qualifies the §7 no-acceptance rule to acceptance only (retained predecessors were accepted when their epoch exceeded the then-held epoch); states that distinct-fork partitions are permanent absent an out-of-band state reset discarding `last_accepted` (a connecting chain cannot bridge distinct `vk_root`s), across §2, the IA row and the fork Decision Table row; requires remaining per-peer-link start capacity (and both per-mission and per-peer-link capacity) for peer selection and start bounds, states at least-1 bounds and non-zero windows for start limits and the reply limit, and counts requester-side ingress in the fetch Decision Table Q5; anchors candidate-mission classification to `GossipObject.domain_id` with consistent payload-mismatch discard; refuses no-op fetches when no integer predecessor epoch exists; clarifies the then-current `last_accepted` during steps 2c/4; qualifies the step-4 previous-root sentence; adds the §7 case (e) served-set removal and the refused-retention-start acceptance to the cap check; corrects the fork row Q2 GossipObject signing cost; and fixes the §8/§11 held-context determinism wording and §9 format-narrowing/retained-set rows. |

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
- RFC-0985 (Networking): The Configuration Carrier

## Related Use Cases

- [Verifiable AI Agents in DeFi](../../../docs/use-cases/verifiable-ai-agents-defi.md)
- [Verifiable Reasoning Traces](../../../docs/use-cases/verifiable-reasoning-traces.md)
- [Probabilistic Verification Markets](../../../docs/use-cases/probabilistic-verification-markets.md)

---

**Version:** 0.2.0
**Submission Date:** 2026-12-25
**Last Updated:** 2026-12-26
**Changes:** Promoted from Draft to Accepted — Ratified v0.2.0. Phases 1–4 implemented; §11 acceptance edits applied to RFC-0854p-a, RFC-0851, RFC-0852 and RFC-0854.
