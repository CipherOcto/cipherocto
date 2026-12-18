# RFC-0958 (Proof Systems): ZK Capability Subclass

## Status

Accepted

> **v1.8 amendment (2026-11-27):** In-place amendment while Accepted. **The ZK
> mint boundary owns the holder DID's form.** RFC-0873 Rule F8 puts the
> rejection of a DID shape the substrate does not own at every boundary
> that reads a DID, and the ZK mint is such a boundary: the holder DID
> enters the message root (Rule F10), so a proof minted over a
> made-up name binds a root over a shape nothing owns. The mint now
> canonicalizes the holder DID before the root is computed and records
> the old-to-new mapping in the bundle (`holder_did_migration`); a
> holder DID that is not a recognized identity form is refused. The
> verifier's holder-DID comparison becomes canonical (Rule F4 / A3)
> rather than a string equality, so a proof names the same holder
> whatever spelling the expectation uses. **The fixture holder DIDs of the
> test vectors changed** — the three ZK mint vectors carried made-up
> names (`did:octo:holder-vector-tv1`, `did:octo:holder-vector-tv2`,
> `did:octo:holder-wholesale`) that the boundary now refuses, so each
> carries the canonical DID of a fixed seed instead. The old-to-new
> mapping is recorded in each fixture's `notes`, and the table in §Test Vectors
> names each vector and refers to the holder key its canonical DID is derived from.
> The vectors' **expected outcomes are unchanged**; only the holder DID
> field of the input changed.
>
> **v1.7 amendment (2026-10-09):** In-place amendment while Accepted, following
> R41. **Corrects v1.6, which was wrong.** The v1.6 delta stated that proof
> replay exposure was `max_age_secs` and that the symmetric `abs_diff` bound was
> flawed because a prover could _back_-date. Both are wrong, and they were wrong
> in the same direction: the prover chooses `current_unix_time`, the circuit
> only asserts it is below the capability expiry, and **front**-dating is what
> extends a proof's life while back-dating kills it at mint. True exposure is
> `max_age_secs + max_prover_future_skew_secs`, and the "asymmetric" pair
> delivered no reduction at all when its two values were equal. Likewise,
> revocation response is `max_age_secs + max_revocation_staleness_secs`, not one
> window. Also: `RevocationSnapshot.version` is deleted (no check read it, and
> the monotonicity floor its rationale implied would break §Determinism); the
> single forward-skew field is split across two trust domains; §Configuration
> Validation is added so policy relationships are enforced rather than
> documented; the revocation lookup moves after STWO verification; and the
> verifier signature regains `accepted_casm_blake3_hashes`, which v1.6's
> const-based CASM check had silently undone against the real implementation.
> A6's verdict drops from MITIGATED to PARTIALLY MITIGATED.
>
> **v1.6 amendment (2026-10-08):** In-place amendment while Accepted. Superseded
> in large part by v1.7; retained in the history because its errors are
> instructive.
>
> **Promotion note (2026-07-21):** Promoted Draft → Accepted. §Adversarial Review (12-finding table) + §Economic Analysis (computational cost + dual-stake + incentive analysis) added per BLUEPRINT v1.3 mandatory sections (gap closure parallel to 6-RFC promotion batch 2026-07-20). 7-day review + 2 maintainer approvals completed per BLUEPRINT.md §RFC Acceptance Process (RFC authored 2026-07-20, review window 2026-07-20 → 2026-07-27 minimum; approval recorded 2026-07-21 by @mmacedoeu + @cipherocto). All 6 Requires RFCs (RFC-0957, RFC-0009, RFC-0102, RFC-0853, RFC-0630, RFC-0126) now Accepted (RFC-0126 + RFC-0630 promoted 2026-07-20; RFC-0957 + RFC-0009 + RFC-0102 + RFC-0853 promoted 2026-07-20).

> **Note:** Filed under **Proof Systems** category (0600-0699) per BLUEPRINT.md §RFC Numbering. Currently at `rfcs/accepted/proof-systems/0958-zk-capability-subclass.md` (R1 M1 fix: was `rfcs/draft/proof-systems/` prior to 2026-07-21 promotion). Originally cited in S05 session plan §3 Step 6 as `rfcs/draft/zk/0958-zk-capability-subclass.md`; corrected path per BLUEPRINT category range (no `zk/` category exists; proof-systems is the canonical location for STARK/Cairo circuits).
>
> **Numbering deviation rationale (R9 fix):** RFC number `0958` falls in the Economics range (0900-0999) per BLUEPRINT.md §RFC Numbering, but RFC-0958 content is Proof Systems (0600-0699). The number `0958` is intentionally retained as part of the RFC-0957 / RFC-0958 / RFC-0959 quota-router RFC family grouping (per master plan §Refers) — the three RFCs share the capability token → ZK subclass → independent settlement chain pipeline and are intentionally numbered together for cross-reference discoverability. Per BLUEPRINT.md "RFC Numbering Authority: RFC numbers are allocated by the CipherOcto maintainers based on the category ranges above" — maintainer discretion applied to retain family grouping. Category placement (path) is correct (`proof-systems/`); only the number deviates.

## Authors

- Author: @cipherocto (S05 ZK capability work, 2026-07-20; v1.2 amendment 2026-07-22 per deferred R1 MEDIUM/LOW findings)
- Co-author: @mmacedoeu (v1.0 maintainer approval; v1.1 + v1.2 amendment sign-off)

## Maintainers

- Maintainer: @cipherocto (CipherOcto maintainers; coordinate promotion to Accepted via 7-day review + 2 maintainer approvals per BLUEPRINT.md §RFC Acceptance Process; v1.0 author + v1.1/v1.2/v1.3 amendment lead)
- Maintainer: @mmacedoeu (CipherOcto maintainer; v1.0 approval + v1.1 + v1.2 + v1.3 amendment sign-off)

## Summary

Defines a **zero-knowledge capability subclass** that extends RFC-0957 (Capability Token Format) with a STARK proof over the macaroon chain. The proof attests, without revealing private inputs, that: (1) the holder possesses a valid capability token rooted in the issuer's secret; (2) axis consumption is within `max_total`; (3) cache classification is consistent with `cache_key_hash`; (4) the capability has not expired; (5) (self-host mode only) the inference execution trace hash matches the output hash. The proof is generated by a Cairo 2.6.0 circuit (`cairo/capability_zk.cairo`) and verified by STWO (`stwo-plugin` crate) wrapped in `crates/quota-router-core/src/zk_verify/capability.rs`. The subclass is **fail-closed** for Wholesale nodes (cannot mint ZK-bearing caps), **default** for SelfHost nodes, and **opt-in** for Hybrid nodes.

## Why Needed

The capability token format (RFC-0957) requires verifiers to hold the macaroon root secret and discharge channel keys. Three operational gaps remain:

1. **Verifier-side root secret custody** — every service that verifies a token must hold the root secret. A compromised verifier can accept FORGED tokens (R1 H14 fix: verifier compromise is acceptance-side, not issuance-side; the issuer's mint secret remains protected). RFC-0957 §Implicit Assumptions IA-6 documents this; ZK subclass reduces the verifier's trust surface to **public inputs only**.
2. **Self-host inference attestation** — when the node serves the in-boundary inference attestation payload kind (the role formerly named `NodeType == SelfHost`), the inference runs in CipherOcto-controlled infrastructure; the provider cannot be relied upon to attest output correctness. RFC-0630 (PoI Consensus) requires execution-trace attestation. The ZK subclass lets the inference worker emit a STARK proof over `(output_hash, trace_hash)` bound to the capability.
3. **Discharge channel proliferation** — rate-limit / revocation / escrow channels each require verifier-side state. The ZK subclass moves the rate-limit check into the circuit (Step 5 sums `axes_consumed` against `max_total` caveat, **v1.2 M16 fix:** the `AmountMax` caveat per RFC-0957 §Caveat::AmountMax is encoded into the circuit via `evaluate_first_party(caveat, pub_inputs)` at Step 3 + the `sum_axes(pub_inputs.axes_consumed) <= lookup_max_total(caveats_full)` assertion at Step 5), eliminating the rate-limit discharge channel entirely (escrow + revocation remain — see §Compatibility).

The subclass is **non-breaking**: existing v1 macaroons continue to verify via RFC-0957. The ZK subclass adds an optional `proof_bundle` field to `CapabilityToken`; verifiers that do not understand the subclass ignore the field (forward-compat) and fall through to RFC-0957 verify.

## Scope

### In Scope

- Cairo 2.6.0 circuit spec for capability attestation (`cairo/capability_zk.cairo`).
- Public/private input schema (6 public, 3-4 private depending on mode).
- ZK mint authority rule (2026-10-07): does not serve the in-boundary attestation kind → REJECT; serves it → DEFAULT ZK; serves it alongside provider-routed work → OPT-IN. Keyed on served payload kinds per RFC-0871, not on a role name.
- STARK proof generation via STWO (`stwo-plugin` crate) and verification wrapper in `crates/quota-router-core/src/zk_verify/capability.rs`.
- Wire format extension to RFC-0957 §Wire Format: append optional `proof_bundle` field after `discharges_bag`.
- Failure modes: `NodeTypeCannotMintZKCap`, `ZkVerifyError`, `StaleProof`, `PublicInputMismatch`, `ClockSkewExceeded` (R3 N5 fix), `UnsupportedCairoVersion`, `WholesaleAttempt`.
- Cross-repo integration with `/home/mmacedoeu/_w/databases/stoolap` `feat/blockchain-sql` branch (CASM compilation + STWO plugin stable-rust vendoring).
- Test vectors at `crates/octo-wallet/tests/fixtures/capability-zk/`.

### Out of Scope

- **On-chain settlement discharge** — RFC-0959 (S03 + S04 independent settlement chain) handles settlement engine execution; the ZK subclass verifies capability claims independent of settlement (ZK verify path is independent of RFC-0959 settlement engine execution per §Dependencies Optional entry). ZK proof may settle on-chain in a future RFC (F8) after RFC-0955 fiat ramp stabilizes. **v1.2 M7 fix:** "independent of settlement engine execution" means the ZK verify path does not require settlement engine state at verify time. However, self-host mode (`output_hash == Some(_)`) POI binding is OPTIONAL via `inference_trace` private witness — the same circuit binds capability + optional PoI, but PoI is consumed inside the circuit assertion, not by RFC-0959 settlement engine.
- **S04 exercise path optional ZK flag** — `missions/archived/completed/0957-b-provider-boundary-exercise-path.md` (S04) MAY consume ZK-bearing caps via optional ZK flag in the 11-step exercise path; this RFC defines the ZK format (wire + verify) but NOT the exercise path integration logic — that lives in mission 0957-b if/when its author chooses to enable the optional ZK flag.
- **ZK over cache hit detection** — already handled by axis classification in S03 (RFC-0959 §Algorithms `cache_classify`); ZK subclass consumes `cache_key_hash` as public input rather than re-proving cache hits. (v1.2 fix: cross-ref RFC-0959 §Algorithms for the upstream `cache_classify` function that ZK subclass consumes via `cache_key_hash: [u8;32]` public input.)
- **ZK for ML fairness proofs** — out of CipherOcto MVP scope. (v1.2 L4 fix: cross-link to `docs/use-cases/hybrid-ai-blockchain-runtime.md` §"Fairness attestation" deferred to post-MVP; not in RFC scope per Out-of-Scope rationale.)
- **Multi-axes ZK extensions** (priority_lane, etc.) — registry allows extension; tracked as F1.
- **Hardware wallet + MPC integration** — Phase H (RFC-0853 F2) and Phase I (RFC-0853 F3); ZK signing key custody inherits from RFC-0009 §Vault — Provider-Key Handling.

## Dependencies

**Requires:**

- **RFC-0957 (Economics: Capability Token Format)** — Accepted 2026-07-20 (S02; promoted from Draft 2026-07-20). The ZK subclass subclasses RFC-0957 `CapabilityToken`; consumes `Macaroon`, `Caveat`, `DischargeMacaroon` types.
- **RFC-0009 (Process: Identity Management)** — Accepted 2026-07-20 (S01; promoted from Draft 2026-07-20 after Planned → Draft promotion 2026-07-19). Provides `holder_did` (DID format) and `IdentityKey` substrate consumed by holder signature check inside the circuit.
- **RFC-0102 (Numeric: Wallet Cryptography)** — Accepted 2026-07-20 (S01). Wallet substrate hosting capability root secret; vault one-shot borrow at circuit-build time.
- **RFC-0853 (Networking: Overlay Cryptography)** — Accepted 2026-07-20 (numeric dep). BLAKE3 primitive used inside circuit for HMAC chain re-derivation + `cache_key_hash`.
- **RFC-0630 (Proof Systems: Proof-of-Inference Consensus)** — Accepted 2026-07-20, sibling. The ZK subclass binds to RFC-0630's PoI proof in self-host mode (`output_hash` + `inference_execution_trace`).
- **RFC-0126 (Numeric: Deterministic Serialization)** — Accepted. `canonical_ser` for caveat values consumed by circuit.
- **RFC-0909 (Economics: Deterministic Quota Accounting)** — Accepted (v69, folder `final/`). Coexistence only — RFC-0958 has no direct dependency; referenced for symmetry with RFC-0959 (which is independent of RFC-0909 per Option A).

**Optional:**

- **RFC-0959 (Economics: Independent Settlement Chain)** — Accepted 2026-07-20 v1.0. The ZK subclass consumes `AskId` + `MicroOCTO_W` types from RFC-0959 §Data Structures as public inputs (`ask_id`, `axes_consumed`); the ZK verify path is INDEPENDENT of RFC-0959 settlement engine execution. RFC-0959 is NOT a Requires dependency (ZK verify can be exercised with synthetic `AskId` + `MicroOCTO_W` values); it is referenced for type compatibility. Per master plan §8 Risk #7: RFC-0909 v69 ↔ v70 transition sync N/A per Option A — RFC-0959 is independent of RFC-0909; no v70 bump required; coexistence only.
- **RFC-0955 (Economics: Model Liquidity Layer)** — Draft. Fiat-ramp layer above settlement; ZK subclass may feed receipt attestation upstream in a future amendment.

> **Dependency Validation Rules (per BLUEPRINT.md v1.3):** All "Requires" RFCs MUST be Accepted before this RFC can be Accepted (BLUEPRINT.md §Dependency Validation Rule 1). All 5 Required RFCs (RFC-0957 + RFC-0009 + RFC-0102 + RFC-0853 + RFC-0630) + RFC-0126 reached Accepted on 2026-07-20 per BLUEPRINT.md Rule 1; this RFC (RFC-0958) promotion to Accepted is unblocked 2026-07-21.

## Design Goals

| Goal                                         | Target                                                                                       | Metric                                                                                                                       |
| -------------------------------------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| **G1: Proof gen latency**                    | <2s for self-host reference trace (≤10K steps); <500ms for Hybrid/Holder mode                | Bench `generate_capability_zk(witness)` on reference HW                                                                      |
| **G2: Verify latency**                       | <100ms per verify (STARK verify is O(log² n))                                                | Bench `verify_capability_zk(proof, public_inputs, verifier_local_unix_time)` (R2 F-N2 fix: arg list expanded for clock skew) |
| **G3: Proof size**                           | 50-500KB (STARK range; depends on trace depth)                                               | Measured against fixture set                                                                                                 |
| **G4: Soundness**                            | 128-bit STARK security (configurable 96-bit for Hybrid mode)                                 | `stwo` parameter selection                                                                                                   |
| **G5: Determinism**                          | Same witness + same circuit → identical proof bytes                                          | Cross-impl test vectors                                                                                                      |
| **G6: ZK mint authority gating fail-closed** | Mint of a ZK cap without the in-boundary attestation payload kind returns error 100% of time | Lint + integration test                                                                                                      |
| **G7: CASM hash stability**                  | Regenerated CASM Blake3 hash matches check-in (drift detected)                               | CI snapshot test                                                                                                             |

## Motivation

### Problem Statement

RFC-0957 defines a bearer-token authorization format whose verifiers must hold the macaroon root secret. Two operational concerns emerge at scale:

1. **Verifier compromise surface**: a verifier holding the root secret of issuer X can forge X's tokens indefinitely. The current mitigation (HSM-stored root secrets, tracked Phase H) reduces but does not eliminate risk.

2. **Self-host inference attestation**: a CipherOcto node serving the in-boundary inference attestation payload kind runs AI inference inside the protocol boundary. RFC-0630 (PoI Consensus) demands execution-trace attestation. The natural primitive for this attestation is a STARK proof over the inference trace, which already integrates with STWO in the stoolap fork.

The ZK capability subclass addresses both: verifiers see only the public inputs (no root secret), and self-host inference workers emit a STARK proof that simultaneously attests capability correctness AND inference trace correctness.

### Desired State

A STARK proof that a verifier can check without holding the macaroon root secret, against public inputs that are insufficient to reconstruct the secret. The proof is mandatory for SelfHost nodes (where inference attestation is required) and optional for Hybrid nodes. Wholesale nodes are structurally excluded from minting ZK-bearing caps because the provider cannot attest its own opaque output.

### Use Case Link

- [Enhanced Quota Router Gateway](../../../docs/use-cases/enhanced-quota-router-gateway.md) — primary motivation; capability token carries authorization from gateway to provider proxy; ZK subclass reduces gateway compromise surface.
- [Hybrid AI Blockchain Runtime](../../../docs/use-cases/hybrid-ai-blockchain-runtime.md) — ZK PoI for self-host inference; the subclass binds RFC-0630 PoI to RFC-0957 capability.
- [Agent Marketplace](../../../docs/use-cases/agent-marketplace.md) — secondary motivation; agents presenting capabilities across providers reduce per-provider trust surface.

## Specification

### System Architecture

```mermaid
graph TB
  Holder[Wallet / Identity Holder] -->|mint capability + ZK witness| Mint[Mint Pipeline]
  Mint -->|self-host only| Worker[Inference Worker]
  Worker -->|ExecutionTrace| Mint
  Mint -->|proof_bundle| Token[CapabilityToken + proof_bundle]
  Token -->|send via HTTP| Proxy[quota-router-core proxy]
  Proxy -->|public inputs| Verify[zk_verify::capability::verify]
  Verify -->|STARK verify via stwo-plugin| STWO[stwo-plugin crate]
  STWO -->|stoolap fork CASM| CASM[compiled capability_zk.cairo CASM]
  Verify -->|Ok| Routed[Request routed]
  Verify -->|Err| Reject[Reject with ZkVerifyError]
```

### ZK Mint Authority Matrix (amended 2026-10-07)

Authority is keyed on whether the node serves the **in-boundary inference
attestation payload kind**, per RFC-0871 §Node Role — Payload-Kind Declared.
It is NOT keyed on a node-role name.

| Node serves in-boundary attestation kind | Mint ZK cap                | Verify ZK cap | Default class                | Override                                    |
| ---------------------------------------- | -------------------------- | ------------- | ---------------------------- | ------------------------------------------- |
| No (pure forwarding to opaque providers) | **REJECTED** (fail-closed) | YES           | n/a                          | n/a                                         |
| Yes (runs inference in-boundary)         | **DEFAULT**                | YES           | `CapabilityClass::ZKBearing` | optional flag to mint v1 (RFC-0957) instead |
| Yes, provider-routed work also present   | **OPT-IN** per capability  | YES           | `CapabilityClass::V1`        | explicit `mint_with_zk()` API call          |

The three operational shapes this previously described — wholesale, self-host,
hybrid — are not lost; they are the three rows expressed by served payload
kinds rather than by a role name. A third-party node that serves the
attestation kind acquires ZK mint authority with no discriminator allocation
and no core edit, which a closed enum could not permit.

Node role itself is defined by RFC-0871, which is the sole reference. The
`NodeType` enum was removed from RFC-0009 on 2026-10-07 (v1.2) because RFC-0871
G1 forbids a central enum for this type; keeping it would have re-imposed the
central-edit constraint the open model exists to remove. This RFC adds
`CapabilityClass { V1, ZKBearing }` to `CapabilityToken`.

### Data Structures

```rust
/// Capability token extended with optional ZK proof bundle.
pub struct CapabilityToken {
    // RFC-0957 fields (unchanged):
    pub root_id: MacaroonId,
    pub root_secret_hash: [u8; 32],
    pub caveats: Vec<Caveat>,
    pub discharges: Vec<DischargeMacaroon>,
    pub holder_did: DID,

    // RFC-0958 extension:
    pub capability_class: CapabilityClass,   // V1 | ZKBearing
    pub proof_bundle: Option<ProofBundle>,   // **v1.2 M17 fix:** Some iff class == ZKBearing.
                                             // V1 class MUST have None; mint API enforces this contract
                                             // via ZkMintError::ClassMismatch if V1 + Some(_).
                                             // Borsh/canonical_ser encoding distinguishes None (0x00 tag)
                                             // from Some(empty) (0x01 + empty ProofBundle) deterministically.
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityClass {
    /// RFC-0957 v1 macaroon only; no STARK proof
    V1,
    /// RFC-0958 ZK subclass; proof_bundle MUST be Some
    ZKBearing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]   // R2 F-N3 fix: Serialize/Deserialize derive required for canonical_ser(ProofBundle)
pub struct ProofBundle {
    /// STARK proof bytes (STWO output)
    pub stark_proof: Vec<u8>,
    /// Public inputs (serialized per §Public Inputs)
    pub public_inputs: PublicInputs,
    /// CASM Blake3 hash at proof gen time (verifier re-checks against compiled CASM)
    pub casm_hash: [u8; 32],
    /// STWO security parameter (96 or 128 bit)
    pub security_bits: u8,
}

/// Public inputs (6 fields per S05 §2 Decision 6 + 1 optional for self-host mode per S05 §3 Step 5 +
/// **v1.4:** `provider_slot_id` slot-binding field).
///
/// **v1.4 slot binding:** `provider_slot_id` is a stable identifier for the
/// provider vault slot (RFC-0009 §Vault — Provider-Key Handling) that the capability is bound to. The
/// proofer MUST source it from the holder's vault slot at mint time; the
/// verifier MUST compare it against the `provider_slot_id` declared in the
/// token envelope (RFC-0957 §Wire Format v3). A proof generated for slot A
/// MUST NOT verify against a token claiming slot B — defense against
/// cross-slot replay where an attacker captures a proof bound to one
/// provider slot and replays it against another.
///
/// Cross-implementation test vectors at §Test Vectors carry concrete slot
/// IDs (e.g., `"slot-alpha-001"`) — no sentinel placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicInputs {
    pub ask_id: AskId,                       // RFC-0959
    pub axes_consumed: Vec<(PricingAxis, MicroOCTO_W)>,  // RFC-0959 canonical
    pub cap_root_hash: [u8; 32],             // BLAKE3(root_secret)
    pub invocation_hash: [u8; 32],           // BLAKE3(canonical_ser(request_body))
    pub holder_did: DID,                     // RFC-0009
    pub current_unix_time: u64,              // wall clock at proof gen
    /// Self-host mode only: inference output hash bound to PoI circuit (RFC-0630 extension per S05 §3 Step 5)
    /// `None` for Hybrid mode (opt-in without PoI); Wholesale unreachable (gating fails before proof gen).
    /// **v1.2 M5 fix:** `Some(_)` is REQUIRED iff the node serves the in-boundary
    /// inference attestation payload kind; mint API enforces this contract.
    /// Emitting one for provider-routed work is rejected at mint time via
    /// `ZkMintError::HybridCannotEmitPoI`.
    /// Omitting it while attesting in-boundary is rejected at mint time via
    /// `ZkMintError::MissingInferenceTrace`.
    /// (Error variant names retain the historical role wording; see RFC-0871
    /// §Node Role — Payload-Kind Declared for the model they implement.)
    pub output_hash: Option<[u8; 32]>,
    /// **v1.4:** provider vault slot ID (RFC-0009 §Vault — Provider-Key Handling). Stable identifier
    /// for the slot that the capability is bound to. Prevents cross-slot
    /// replay; consumed by both proofer (mint-side, sourced from vault) and
    /// verifier (compare-side, sourced from token envelope).
    pub provider_slot_id: String,
}

/// **v1.7:** the verifier's view of revocation state. Read at verify time
/// through a typed query boundary (RFC-0009 §Principle 12 — storage is not a
/// protocol), never cached past `max_revocation_staleness_secs`.
///
/// Read **once**, at the top of verification, and never re-read. A second read
/// after the revocation check would re-open the window the staleness bound was
/// chosen to close.
///
/// `revoked_identities` MUST be the *complete* revocation set as of
/// `effective_at`. A store that is merely "fresh by timestamp" — a lagging
/// replica, a partial compaction, an incremental-write bug — presents a
/// snapshot that is fresh by every measure this struct exposes and still omits
/// a revoked identity. The verifier cannot detect that, so the obligation has to
/// sit on the store.
///
/// **There is no `version` field.** v1.6 shipped one, justified as defence
/// "against a clock that is wrong in the favourable direction", and no check
/// ever read it. Implementing it as a monotonicity floor would mean a check
/// whose result depends on what this verifier saw before, which §Determinism
/// forbids outright: a Class A function must return identical results for
/// identical inputs. Rather than keep a field whose stated purpose no code
/// performed, the type is now just a timestamp plus a set, and the clock's
/// trustworthiness is carried as an IA instead of as a doc comment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevocationSnapshot {
    /// Wall clock at which this revocation set became current.
    pub effective_at: u64,
    /// Identity-scoped. An identity revocation covers every key registered to
    /// it in every algorithm (RFC-0009 §Dual-format signature algorithms and
    /// the ZK-capable key), so a key that was never individually revoked is
    /// still refused when its identity is suspended.
    ///
    /// Per R41: MUST NOT be an unbounded materialisation. A verifier MUST
    /// receive an indexed lookup result (see §Configuration Validation), and a
    /// `Vec::contains` scan over an unbounded revoked set has no relationship to
    /// the G2 sub-100ms target.
    pub revoked_identities: Vec<DID>,
}

/// **v1.7:** verifier-side freshness policy.
///
/// These are deployment parameters, not protocol constants, and they are NOT
/// independently tunable — see §Configuration Validation. The relationships
/// between them are load-bearing and a policy that violates them is rejected at
/// construction rather than silently accepted.
#[derive(Debug, Clone)]
pub struct VerifierFreshnessPolicy {
    /// How stale a proof's claimed `current_unix_time` may be.
    ///
    /// This bounds the proof's age only. The proof's *total lifetime* from mint
    /// is `max_age_secs + max_prover_future_skew_secs`, because the prover
    /// chooses `current_unix_time` and front-dating it is free up to the
    /// capability's expiry. Size it as a lifetime, not as an age.
    pub max_age_secs: u64,
    /// Forward tolerance for the **prover's** clock only.
    ///
    /// MUST be at most `max_age_secs / 10` (§Configuration Validation). This is
    /// the field that silently sets the floor under replay exposure, so it is
    /// sized to prover clock discipline and nothing else.
    pub max_prover_future_skew_secs: u64,
    /// Forward tolerance for the **revocation store's** `effective_at`.
    ///
    /// A different trust domain from the prover's clock: this one is first
    /// party, and sized to intra-cluster clock agreement — seconds, not hours.
    /// MUST be at least 1 so that a strict configuration cannot self-DoS on
    /// sub-second clock disagreement between the store's write timestamp and
    /// the verifier's read clock.
    pub max_snapshot_future_skew_secs: u64,
    /// How stale the revocation snapshot may be.
    ///
    /// This bounds the revocation *response time*, not replay: a stale snapshot
    /// means revocation takes longer to bite. Combined with the proof's own
    /// lifetime, a revocation committed at `R` may still be invisible until
    /// `R + max_age_secs + max_revocation_staleness_secs`. MUST be at most
    /// `max_age_secs` (§Configuration Validation), and in practice an order of
    /// magnitude below it.
    pub max_revocation_staleness_secs: u64,
}

impl VerifierFreshnessPolicy {
    /// **v1.7:** constructor validation. R41 found the same constraint stated
    /// as SHOULD in §Data Structures and MUST in §Time Bounds, with nothing
    /// enforcing either. Making it MUST obliges it to be enforced somewhere, so
    /// it lives here and an invalid policy cannot be constructed.
    ///
    /// Rejected:
    /// - `max_prover_future_skew_secs * 10 > max_age_secs`. This is the check
    ///   that makes the asymmetry worth anything. Without it, a policy with
    ///   both values at 300 reproduces the pre-v1.6 symmetric bound exactly,
    ///   and the asymmetric form delivers zero reduction while appearing to
    ///   deliver some.
    /// - `max_revocation_staleness_secs > max_age_secs`.
    /// - `max_snapshot_future_skew_secs == 0`, which would make every
    ///   verification fail on sub-second clock disagreement.
    pub fn new(/* ... */) -> Result<Self, PolicyError>;
}

/// Private witness (4 fields per S05 §2 Decision 7 + R1 fix C1: holder_sig is private).
#[derive(Debug, Clone)]
pub struct PrivateWitness {
    pub cap_root_secret: [u8; 32],           // macaroon root secret (NEVER serialized after proof gen)
    pub holder_sig: Ed25519Signature,        // RFC-0957 holder signature (private; STARK proves check)
    pub caveats_full: Vec<Caveat>,           // full caveat list incl. bound to circuit
    pub discharges_full: Vec<DischargeMacaroon>,  // full discharge macaroons
    /// Self-host mode only: inference execution trace
    pub inference_trace: Option<ExecutionTrace>,
}

// R2 F-N1 fix: Ed25519Signature type sourced from ed25519-dalek crate (RFC-0009 §Identity
// substrate consumes this crate). Cross-ref RFC-0009 §Vault — Provider-Key Handling substrate for the wrapping
// SecureEd25519Signature (zeroize-on-drop) variant used in production.

#[derive(Debug, Clone)]
pub struct ExecutionTrace {
    pub step_records: Vec<TraceStep>,
    pub output_hash: [u8; 32],
}

#[derive(Debug, Clone)]
pub struct TraceStep {
    pub op: TraceOp,
    pub input_hash: [u8; 32],
    pub output_hash: [u8; 32],
}
```

### Algorithms

#### Circuit (`cairo/capability_zk.cairo`)

The Cairo circuit is the canonical proof generator. Pseudocode (Cairo 2.6.0 syntax):

```cairo
fn main() -> felt252 {
    let pub_inputs = read_public_inputs();
    let priv_witness = read_private_witness();

    // 1. Verify holder signature (Ed25519). holder_sig is private witness (R1 C1 fix);
    //    STARK proves signature was checked without revealing it.
    //
    //    IMPLEMENTATION STATUS: the conformant verifier exists and is pinned
    //    against three RFC 8032 §7.1 vectors as `verify_with_challenge`, but it
    //    is NOT wired into `main`, and must not be at the current parameters.
    //    Measured at 44,443 CASM words — 13.8x the committed circuit, 12.4x the
    //    AC-4 ceiling of 110 KB, and 2.7x past the top of G3's band. The cost is
    //    two scalar multiplications over GF(2^255-19), not SHA-512.
    //
    //    Two corollaries the pseudocode above does not show:
    //      - The challenge hash `SHA-512(R || A || M) mod L` is supplied by the
    //        verifier as a public input rather than computed in-circuit. R, A
    //        and M are public in Ed25519, so nothing is exposed, and the
    //        512-to-253-bit reduction disappears.
    //
    //        corelib's SHA-512 is not an alternative. It is
    //        `sha512_process_block_syscall`, which lowers to a host-side hint
    //        plus a memory read, so the digest is whatever the prover's handler
    //        returned. Setting `allow_syscalls: true` does make it compile and
    //        prove — measured end to end — but the proof statement has no hint
    //        field, so a handler returning zeros yields the same kind of proof.
    //        It also costs about 1,052 CASM words per block. Poseidon, by
    //        contrast, lowers to pure CASM and is what this circuit already
    //        uses.
    //      - Promoting this step is a decision about STWO parameters and about
    //        which primitive occupies the holder-signature slot, not about
    //        finishing an implementation. See RFC-0974 §Step 1.
    let holder_sig = priv_witness.holder_sig;
    let msg = canonical_ser(pub_inputs.holder_did || pub_inputs.ask_id || pub_inputs.cap_root_hash);
    let holder_pk = did_resolve_pubkey(pub_inputs.holder_did);
    assert(ed25519_verify(holder_sig, msg, holder_pk) == 1, 'HolderSigInvalid');

    // 2. Verify HMAC-BLAKE3 macaroon chain. Per RFC-0853 §HMAC-BLAKE3:
    //    hmac_chain(prev, msg) = blake3_keyed_hash(derive_key("capability.cairo.chain", prev), msg).
    //    The root_secret is the INITIAL input (not the BLAKE3 key) so the final
    //    cap_root_hash = BLAKE3(root_secret) when there are no caveats, and the
    //    chain length is the caveat count + 1.
    let mut current_sig = priv_witness.cap_root_secret;
    for caveat in priv_witness.caveats_full {
        let msg = canonical_ser(caveat);
        let key = blake3::derive_key("capability.cairo.chain", &current_sig);
        current_sig = blake3_keyed_hash(key, msg);
    }
    assert(current_sig == pub_inputs.cap_root_hash, 'ChainMismatch');

    // 3. Evaluate first-party caveats (non-time: AmountMax, Model, etc.)
    for caveat in priv_witness.caveats_full {
        evaluate_first_party(caveat, pub_inputs);
    }

    // 4. Verify discharges' HMAC chains (each channel's root secret resolved in witness)
    for discharge in priv_witness.discharges_full {
        verify_discharge(discharge, channel_providers_in_witness);
    }

    // 5. Sum axes_consumed, bound against max_total
    let total: MicroOCTO_W = sum_axes(pub_inputs.axes_consumed);
    let max_total = lookup_max_total(priv_witness.caveats_full);
    assert(total <= max_total, 'AxesExceededMaxTotal');

    // 6. Self-host only: verify inference trace hash matches output hash.
    //    Trace canonicalization (R1 C4 fix): each TraceStep encoded as
    //    felt252 triple via poseidon_hash(op_as_felt || input_hash_4_felts || output_hash_4_felts).
    //    The trace_root_hash = poseidon_hash([step_root for step in step_records]).
    if let Some(trace) = priv_witness.inference_trace {
        let trace_hash = poseidon_hash_trace(&trace.step_records);
        let expected_output_hash = pub_inputs.output_hash.expect('SelfHost requires output_hash');
        assert(trace_hash == expected_output_hash, 'TraceHashMismatch');
    }

    // 7. Capability not expired at current_unix_time
    let before = lookup_before(priv_witness.caveats_full);
    assert(pub_inputs.current_unix_time <= before, 'Expired');

    return 1;  // proof is valid; proof builder panics on any assert failure
}
```

The circuit is **deterministic (Class A)**: identical `(private_witness, public_inputs)` produces byte-identical STARK proof. STWO's Fiat-Shamir transform derives randomness deterministically from the public input transcript (v1.2 M4 fix: NO internal nonce in Fiat-Shamir mode; the previous v1.0 phrasing "internal randomness" was misleading — randomness is derived from the public inputs themselves, not from an internal source).

#### Proof Generation

```rust
// crates/octo-wallet/src/cap/zk_mint.rs
fn mint_with_zk(
    witness: &PrivateWitness,
    public_inputs: &PublicInputs,
    casm_hash: [u8; 32],
) -> Result<ProofBundle, ZkMintError> {
    // 1. ZK mint authority gating (fail-closed when the node does not serve
    //    the in-boundary inference attestation payload kind)
    if node_type == NodeType::Wholesale {
        return Err(ZkMintError::NodeTypeCannotMintZKCap);
    }
    // 2. Capability class MUST be ZKBearing
    if capability_class != CapabilityClass::ZKBearing {
        return Err(ZkMintError::ClassMismatch);
    }
    // 3. Self-host only: witness must include inference_trace
    if node_type == NodeType::SelfHost && witness.inference_trace.is_none() {
        return Err(ZkMintError::MissingInferenceTrace);
    }
    // 4. CASM hash MUST match compiled CASM at proof gen time
    if casm_hash != COMPILED_CASM_BLAKE3_HASH {
        return Err(ZkMintError::CasmHashMismatch { expected: COMPILED_CASM_BLAKE3_HASH, got: casm_hash });
    }
    // 5. Generate STARK proof via STWO plugin
    let stark_proof = stwo_plugin::prove(casm_bytes, witness, public_inputs)?;
    Ok(ProofBundle {
        stark_proof,
        public_inputs: public_inputs.clone(),
        casm_hash,
        security_bits: 128,  // 96 for Hybrid opt-in
    })
}
```

#### Verification

```rust
// crates/quota-router-core/src/zk_verify/capability.rs
// Per R41: v1.6 replaced this block's CASM check with a single const, which
// silently undid the N=2 rotation grace the real signature carries. Restored
// to `accepted_casm_blake3_hashes` to match `capability.rs` and the R1 H13
// migration design. The v1.6 and v1.7 freshness/revocation steps below are
// NOT yet in the file — `capability.rs` still holds the symmetric `abs_diff`
// against `MAX_SKEW_SECS` and has no revocation step.
fn verify_capability_zk(
    proof: &ProofBundle,
    expected_public_inputs: &PublicInputs,
    accepted_casm_blake3_hashes: &[[u8; 32]], // R1 H13 — N=2 rotation grace
    verifier_local_unix_time: u64,        // R1 H8 fix; trust root per IA-6
    revocation: &RevocationSnapshot,      // v1.7: read at verify time, never cached past policy
    policy: &VerifierFreshnessPolicy,     // v1.7: deployment policy, validated at construction
) -> Result<(), ZkVerifyError> {
    // 1. Public inputs MUST match expected (defense against replay with stale inputs)
    if proof.public_inputs != *expected_public_inputs {
        return Err(ZkVerifyError::PublicInputMismatch);
    }
    // 2. CASM hash MUST match one of the accepted compiled CASM digests at
    //    verify time (drift detection, with R1 H13 rotation grace).
    if !accepted_casm_blake3_hashes.contains(&proof.casm_hash) {
        return Err(ZkVerifyError::CasmHashMismatch);
    }
    // 3. Freshness window (v1.7 — corrected). R1 H8 introduced a symmetric
    //    `abs_diff(now, t) <= 300`. v1.6 replaced that with an asymmetric pair
    //    and claimed the exposure was `max_age_secs`. Both were wrong, and the
    //    error ran in the same direction twice:
    //
    //    The prover chooses `current_unix_time`; the circuit only asserts
    //    `current_unix_time <= before` (the capability's expiry, typically far
    //    future). So the prover may set it to anything up to `before`. A proof
    //    is accepted at verifier time `T` iff `c ∈ [T - max_age, T + future]`,
    //    and minted at `M` it survives until `T = c + max_age`. MAXIMISING `c`
    //    maximises survival — so **front**-dating buys the extra lifetime, and
    //    back-dating kills the proof at mint.
    //
    //    Total lifetime is therefore `max_age_secs + future_skew`, not
    //    `max_age_secs`. With both set to 300 the "asymmetric" pair is the
    //    original symmetric bound. The asymmetry only buys anything when the
    //    forward tolerance is far smaller than the past one, which is why
    //    `VerifierFreshnessPolicy::new` rejects policies that do not enforce it.
    let age = verifier_local_unix_time.saturating_sub(proof.public_inputs.current_unix_time);
    if age > policy.max_age_secs {
        return Err(ZkVerifyError::ProofTooOld { age_secs: age, max_secs: policy.max_age_secs });
    }
    let prover_future_skew = proof.public_inputs.current_unix_time.saturating_sub(verifier_local_unix_time);
    if prover_future_skew > policy.max_prover_future_skew_secs {
        return Err(ZkVerifyError::ClockSkewExceeded {
            skew: prover_future_skew,
            max: policy.max_prover_future_skew_secs,
        });
    }
    // 4. STWO verify. Ordered BEFORE the revocation lookup (v1.7): the
    //    revocation read is the most expensive non-STARK operation in this
    //    function, and running it ahead of STWO verification makes it
    //    reachable by an unauthenticated caller submitting a garbage proof
    //    with a chosen `holder_did`. The "structural checks first, they are
    //    cheap" rationale that orders steps 1-3 does not extend to step 4.
    stwo_plugin::verify(
        &proof.stark_proof,
        &proof.public_inputs,
        proof.security_bits,
    )?;
    // 5. Revocation (v1.7). MANDATORY, on every ZK path, fail-closed. This is
    //    the check most likely to be skipped, because rate-limit was genuinely
    //    eliminated by moving it into the circuit while revocation could not be
    //    — see §Adversary Analysis A6.
    //
    //    Note what this does NOT cover. RFC-0009 A14 requires a per-key
    //    revocation gate (`VerificationMethod.revoked_at`) consulted before
    //    this identity gate. That gate is enforced by the verifier when it
    //    resolves the DID out of circuit, which §Algorithms step 5 does not yet
    //    do — it resolves inside the circuit instead. Until that is fixed, a
    //    compromised *key* on a sound identity passes this check. Tracked as
    //    F7, and it needs a circuit change rather than a verifier one.
    let snapshot_age = verifier_local_unix_time.saturating_sub(revocation.effective_at);
    if snapshot_age > policy.max_revocation_staleness_secs {
        return Err(ZkVerifyError::RevocationStateStale {
            age_secs: snapshot_age,
            max_secs: policy.max_revocation_staleness_secs,
        });
    }
    // A snapshot dated in the future saturates `snapshot_age` to 0 and would
    // otherwise pass as maximally fresh. This bounds the offset, and only the
    // offset — a store whose clock runs permanently ahead stays permanently
    // fresh for as long as it stays ahead. It is sized against first-party
    // clock agreement, not against prover drift, so it is not widened by a
    // loose prover setting.
    let snapshot_future = revocation.effective_at.saturating_sub(verifier_local_unix_time);
    if snapshot_future > policy.max_snapshot_future_skew_secs {
        return Err(ZkVerifyError::RevocationSnapshotFuture {
            ahead_secs: snapshot_future,
            max_secs: policy.max_snapshot_future_skew_secs,
        });
    }
    if revocation.revoked_identities.contains(&proof.public_inputs.holder_did) {
        return Err(ZkVerifyError::IdentityRevoked { holder_did: proof.public_inputs.holder_did.clone() });
    }
    Ok(())
}
```

### Revocation and freshness

**Why revocation is not in the circuit.** A STARK commits to a trace over fixed
public inputs; nothing mutable is reachable from inside a proof, so revocation
_cannot_ be constrained in-circuit and no amount of circuit work changes that.
The obvious alternative — commit a revocation-set Merkle root as a public input
and prove non-membership — is rejected: the set mutates, so the root changes and
every outstanding proof breaks on every revocation event, which is exactly the
semantics the direct check already delivers, while non-membership in an
append-only set is the hard case (false negatives begin appearing as leaves
fill) and costs real CASM plus a coordination requirement on every verifier.

**Why an identity-scoped check rather than a key-scoped one.** RFC-0009 v1.3
puts two algorithms on one identity, so a revocation keyed on the public key
alone would miss an identity that is suspended without any individual key being
revoked. Revocation is therefore keyed on `holder_did`, which the circuit
already binds as a public input — so this costs no extra constraint.

**The two residual figures, stated honestly (corrected in R41).** v1.6 stated
both as single windows. Neither is:

- **Proof lifetime** from mint is `max_age_secs + max_prover_future_skew_secs`,
  because the prover controls `current_unix_time` and front-dating it extends
  survival. v1.6 attributed the symmetric bound's extra exposure to
  _back_-dating, which is exactly backwards — back-dating shortens a proof's
  life to zero.
- **Revocation response time** is `max_age_secs + max_revocation_staleness_secs`.
  A revocation committed at `R` can still be invisible at
  `R + max_age_secs + max_revocation_staleness_secs`: the proof may already be
  `max_age_secs` old on arrival, and the snapshot may lag by the staleness bound
  on top of that. Staleness does not make replay unbounded — the proof window
  still bounds it. It makes revocation slow, which is a different problem.

Size the policy against those sums, not against the individual fields. A
deployment needing faster revocation cuts `max_age_secs` **and**
`max_revocation_staleness_secs`; cutting only the first leaves the response time
floored by the staleness bound.

**What this does not yet cover.** RFC-0009 A14's per-key revocation gate is not
enforced on this path, because §Algorithms still resolves the DID inside the
circuit. A compromised _key_ on a sound identity passes the identity check.
Closing it is a circuit change, tracked as a follow-on amendment, not a verifier
fix.

#### Wire Format Extension

```
capability_token_v2 := base64url(macaroon_bytes)
                    || "."
                    || base64url(holder_sig)
                    || "."
                    || base64url(discharges_bag)
                    || "."                              // NEW separator (RFC-0958)
                    || base64url(proof_bundle)         // NEW (RFC-0958); empty string if class == V1
```

`proof_bundle` is `canonical_ser(ProofBundle)` per RFC-0126 (R1 C5 fix — was Borsh in v1.0; corrected to match the project's canonical serialization substrate). Deterministic encoding. Verifiers that understand v2 parse the optional 4th segment; v1 verifiers split on first 3 dots and ignore the rest (forward-compat per RFC-0957 §Compatibility).

**Wire format V1 class (R1 H11 fix):** when `capability_class == V1`, the 4th separator `.` and empty `proof_bundle` segment MUST still be emitted (preserves segment count for parser). v2 parsers distinguish V1 vs ZKBearing by checking the 4th segment's content (empty = V1; non-empty = ZKBearing).

#### NodeType Gating Rule

The gating rule is enforced in three places:

1. **Mint time** (`crates/octo-wallet/src/cap/zk_mint.rs::mint_with_zk`) — fail-closed when the node does not serve the in-boundary inference attestation payload kind.
2. **Capability class registry** — a node not serving that kind cannot register `CapabilityClass::ZKBearing`.
3. **CI lint** — forbid `mint_with_zk` calls in code paths gated off the attestation kind; integration test asserts the error is returned.

Implementation note: the role-name projection (`NodeType`) is retained in
`crates/octo-wallet/src/node.rs` as a computed view for CLI and storage, so
the three enforcement points above currently read it rather than querying
served payload kinds directly. Migration to payload-kind-keyed enforcement is
tracked in RFC-0973. The projection is not a wire discriminator and MUST NOT
be treated as an authorization input.

### Lifecycle Requirements

The ZK subclass adds new states to RFC-0957's `CapabilityToken` state machine. The new states:

```mermaid
stateDiagram-v2
    [*] --> Minted: holder_sign + zk_mint (SelfHost/Hybrid)
    Minted --> ProofGenerated: stwo_plugin::prove returns Ok
    ProofGenerated --> InFlight: HTTP X-Capability-Token sent
    ProofGenerated --> ProofStale: casm_hash mismatch at gen time
    ProofGenerated --> WholesaleAttempt: NodeType::Wholesale forced mint
    InFlight --> Verified: zk_verify::capability::verify returns Ok
    InFlight --> ZkVerifyError: STARK verify fails
    InFlight --> PublicInputMismatch: proof.public_inputs != expected
    InFlight --> ClockSkewExceeded: proof.current_unix_time beyond verifier_local by more than the policy bound
    InFlight --> ProofTooOld: age exceeds max_age_secs
    InFlight --> RevocationStateStale: snapshot age exceeds max_revocation_staleness_secs
    InFlight --> RevocationSnapshotFuture: snapshot ahead of verifier clock by more than max_snapshot_future_skew_secs
    InFlight --> IdentityRevoked: holder_did present in snapshot
    Verified --> Consumed: settlement complete (RFC-0959)
    ProofStale --> [*]
    WholesaleAttempt --> [*]
    ZkVerifyError --> [*]
    PublicInputMismatch --> [*]
```

| From                | To                       | Trigger                                                                                                                                                                                         | Deterministic?                                                                                             | Side Effects                                                                                                                                                     | Signing Requirement                                                           |
| ------------------- | ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| `[*]`               | Minted                   | `mint_with_zk(witness, public_inputs, casm_hash)` returns Ok; holder signs (RFC-0957 path)                                                                                                      | **Yes** (v1.2 M3 fix: holder signing is RFC-0957 path; STWO Fiat-Shamir is not invoked at this transition) | Emit `TokenMinted { root_id, capability_class: ZKBearing }` per RFC-0957 §Lifecycle                                                                              | Holder signs `Ed25519(holder_seed, canonical_ser(root_id \|\| caveats_wire))` |
| Minted              | ProofGenerated           | `stwo_plugin::prove(witness, public_inputs)` returns Ok                                                                                                                                         | Yes (modulo STWO Fiat-Shamir)                                                                              | Emit `ZkProofGenerated { root_id, proof_size_bytes }`                                                                                                            | n/a (proof itself is the attestation)                                         |
| ProofGenerated      | InFlight                 | HTTP request issued with `X-Capability-Token` header carrying `proof_bundle_borsh` 4th segment                                                                                                  | Yes (request is a discrete event)                                                                          | Log request (root_id only, never contents)                                                                                                                       | n/a                                                                           |
| ProofGenerated      | ProofStale               | `casm_hash != COMPILED_CASM_BLAKE3_HASH` at gen time                                                                                                                                            | Yes                                                                                                        | Emit `ZkProofStale { root_id, casm_hash }` event; **proof_bundle_borsh NEVER transmitted** (no HTTP request issued); holder must regenerate against current CASM | n/a                                                                           |
| ProofGenerated      | WholesaleAttempt         | `node_type == Wholesale` AND `mint_with_zk` called (Note: Wholesale gating at mint prevents entering ProofGenerated for Wholesale; this row covers the race where NodeType downgrades mid-mint) | Yes                                                                                                        | Emit `WholesaleAttemptBlocked { node_did }`; **proof_bundle_borsh NEVER transmitted**; proof discarded by holder                                                 | n/a                                                                           |
| InFlight            | Verified                 | `verify_capability_zk(proof, expected_public_inputs, accepted_casm_blake3_hashes, verifier_local_unix_time, revocation, policy)` returns Ok (v1.7 arg list)                                     | Yes                                                                                                        | Emit `TokenVerified { root_id }`                                                                                                                                 | n/a                                                                           |
| InFlight            | ZkVerifyError            | STWO verify returns Err                                                                                                                                                                         | Yes                                                                                                        | Emit `ZkVerifyError { root_id, reason }`                                                                                                                         | n/a                                                                           |
| InFlight            | PublicInputMismatch      | `proof.public_inputs != expected_public_inputs` at verify time                                                                                                                                  | Yes                                                                                                        | Emit `PublicInputMismatch { root_id, expected_ask_id, got_ask_id }`                                                                                              | n/a                                                                           |
| InFlight            | ClockSkewExceeded        | prover `current_unix_time` is further ahead of `verifier_local_unix_time` than `max_prover_future_skew_secs`                                                                                    | Yes                                                                                                        | Emit `ClockSkewExceeded { root_id, skew_secs, max_secs }`                                                                                                        | n/a                                                                           |
| InFlight            | ProofTooOld              | `verifier_local_unix_time - current_unix_time > max_age_secs`                                                                                                                                   | Yes                                                                                                        | Emit `ProofTooOld { root_id, age_secs, max_secs }`                                                                                                               | n/a                                                                           |
| InFlight            | RevocationStateStale     | `verifier_local_unix_time - revocation.effective_at > max_revocation_staleness_secs`                                                                                                            | Yes                                                                                                        | Emit `RevocationStateStale { root_id, age_secs, max_secs }`                                                                                                      | n/a                                                                           |
| InFlight            | RevocationSnapshotFuture | `revocation.effective_at - verifier_local_unix_time > max_snapshot_future_skew_secs`                                                                                                            | Yes                                                                                                        | Emit `RevocationSnapshotFuture { root_id, ahead_secs, max_secs }` — distinct remedy from stale: the store clock is wrong, not the read old                       | n/a                                                                           |
| InFlight            | IdentityRevoked          | `holder_did` present in the snapshot's revoked set                                                                                                                                              | Yes                                                                                                        | Emit `IdentityRevoked { root_id, holder_did }`                                                                                                                   | n/a                                                                           |
| Verified            | Consumed                 | Settlement complete (RFC-0959 v2.0 independent settlement chain)                                                                                                                                | Yes                                                                                                        | Emit `TokenConsumed { root_id, settlement_receipt_hash }`                                                                                                        | n/a                                                                           |
| ProofStale          | `[*]`                    | Terminal sink (proof discarded)                                                                                                                                                                 | Yes                                                                                                        | n/a                                                                                                                                                              | n/a                                                                           |
| WholesaleAttempt    | `[*]`                    | Terminal sink (mint rejected)                                                                                                                                                                   | Yes                                                                                                        | n/a                                                                                                                                                              | n/a                                                                           |
| ZkVerifyError       | `[*]`                    | Terminal sink (request denied)                                                                                                                                                                  | Yes                                                                                                        | n/a                                                                                                                                                              | n/a                                                                           |
| PublicInputMismatch | `[*]`                    | Terminal sink (request denied)                                                                                                                                                                  | Yes                                                                                                        | n/a                                                                                                                                                              | n/a                                                                           |
| ClockSkewExceeded   | `[*]`                    | Terminal sink (request denied; holder must re-mint with synchronized clock; R3 N5 fix)                                                                                                          | Yes                                                                                                        | n/a                                                                                                                                                              | n/a                                                                           |

#### Liveness Check

`CapabilityToken.proof_bundle.casm_hash` is verified against the compiled CASM at every verify call (no caching); ensures CASM drift is detected immediately.

#### Recovery Semantics

- **CASM drift** (compiled CASM hash changes) — all in-flight proofs become `ProofStale`; holder must regenerate. Acceptable: CASM regeneration is a rare event (only on circuit changes).
- **STWO plugin upgrade** — verifies against the new plugin's CASM hash; old proofs become stale if CASM hash changed.
- **CASM version retention (R1 H13 fix)** — verifier retains the previous N=2 CASM versions (compile-time configurable) so that in-flight proofs generated against recent-but-superseded CASM versions continue to verify for a grace window (default 7 days). After grace window, only current CASM is accepted.
  - **R2 F-N5 mechanism:** CASM bundles shipped as a versioned directory (`cairo/casms/v{N}/casm.bin`); verifier loads up to N=2 most recent versions matching `casm_hash`. Build pipeline emits one bundle per circuit change.
- **PublicInputMismatch** — proof was generated against different inputs; reject without retry.
- **Cross-verifier CASM hash drift (R1 H9 fix)** — different verifier builds (different stwo-plugin commits) may have different CASM hashes; one accepts a proof the other rejects. Verifiers MUST pin stwo-plugin commit hash per `Cargo.toml` (workspace-level `[workspace.dependencies] stwo-plugin = { git = "...", rev = "<pinned>" }`, R2 F-N4 fix: clarifies location — workspace-level pinning ensures uniform verifier binary outputs); weekly diff vs upstream per master plan §8 Risk #6.

#### Time Bounds

| Bound                         | Value                                              | Rationale                                                                                                                                                                                                                                                     |
| ----------------------------- | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Proof gen                     | <2s reference HW (G1)                              | Self-host latency budget                                                                                                                                                                                                                                      |
| Verify                        | <100ms (G2)                                        | In-line verify per request                                                                                                                                                                                                                                    |
| CASM validity                 | Permanent until circuit change                     | No TTL; CASM hash drift is the only invalidation                                                                                                                                                                                                              |
| PublicInputMismatch window    | N/A (deterministic)                                | Proof MUST match expected inputs exactly                                                                                                                                                                                                                      |
| Prover clock tolerance        | `max_prover_future_skew_secs`, deployment policy   | R1 H8 introduced the check; **v1.6** split it into two trust domains; **v1.7** sized it against prover clock discipline and capped it at `max_age_secs / 10`. Forward-dating is what extends a proof's life, so this value sets a floor under replay exposure |
| Proof freshness window        | `max_age_secs`, deployment policy                  | **v1.7:** bounds a proof's _age_, not its lifetime. Total lifetime is `max_age_secs + max_prover_future_skew_secs`                                                                                                                                            |
| Revocation snapshot staleness | `max_revocation_staleness_secs`, deployment policy | **v1.7:** MUST be at most `max_age_secs` (enforced by `VerifierFreshnessPolicy::new`). Bounds revocation _response time_, not replay. Total response is `max_age_secs + max_revocation_staleness_secs`                                                        |
| Snapshot forward tolerance    | `max_snapshot_future_skew_secs`, deployment policy | **v1.7:** split from the prover tolerance per R41. First-party clock agreement, seconds not hours; MUST be at least 1                                                                                                                                         |

## Configuration Validation

**v1.7, added per R41.** RFC-0958 had no such section, and that absence is what
let four independent defects through: a policy relationship stated as SHOULD in
one section and MUST in another, a shared tolerance silently weakening a control
in the other trust domain, an unbounded revoked-set materialisation, and a
claim that snapshot staleness made replay unbounded when it does not.

A `VerifierFreshnessPolicy` MUST be constructed through
`VerifierFreshnessPolicy::new`, which rejects:

| Condition                                         | Why it is rejected                                                                                                                 |
| ------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `max_prover_future_skew_secs * 10 > max_age_secs` | Without this the asymmetric pair reproduces the pre-v1.6 symmetric bound and delivers no reduction while appearing to deliver some |
| `max_revocation_staleness_secs > max_age_secs`    | Response time then exceeds `2 x max_age_secs`                                                                                      |
| `max_snapshot_future_skew_secs == 0`              | Every verification fails on sub-second disagreement between the store's write clock and the verifier's read clock                  |

An implementation MUST NOT provide a constructor that bypasses these checks.

The revocation lookup MUST be served by an indexed query against the store. The
verifier MUST NOT receive an unbounded materialisation of the revoked set:
`revoked_identities` is the _result_ of a lookup for one `holder_did`, not the
whole registry, and a `Vec::contains` over an unbounded set has no stated
relationship to the G2 sub-100ms target. The revoked set is a string-typed
`DID` comparison and is not constant-time; it is a set membership test, not a
secret-dependent comparison, so this is recorded rather than mitigated.

## Determinism Requirements

Per BLUEPRINT.md, every RFC MUST include an RFC-0008 execution class mapping.

| RFC-0958 Operation                                     | Execution Class                | Rationale                                                                                                                                                  |
| ------------------------------------------------------ | ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cairo circuit execution (private witness evaluation)   | **A** (Protocol Deterministic) | Cairo 2.6.0 deterministic; same witness → same trace                                                                                                       |
| STARK proof generation (STWO)                          | **A**                          | Fiat-Shamir transform derives randomness deterministically from public inputs + transcript; same witness + same circuit → byte-identical proof (R1 C3 fix) |
| STARK proof verification (STWO)                        | **A**                          | STWO verify is deterministic; same proof + public inputs → same verdict                                                                                    |
| Public input serialization                             | **A**                          | RFC-0126 `canonical_ser` per R1 C5 fix (replaces Borsh for `proof_bundle`)                                                                                 |
| Holder signature verification inside circuit (Ed25519) | **A**                          | RFC 8032 deterministic; same message + key → same verdict                                                                                                  |
| NodeType gating check                                  | **A**                          | Enum match deterministic                                                                                                                                   |
| CASM hash computation                                  | **A**                          | BLAKE3 deterministic                                                                                                                                       |
| Inference trace hash (Poseidon)                        | **A**                          | Poseidon permutation deterministic                                                                                                                         |

**Determinism contract (R1 C3 fix):** Both proof generation AND verification are **Class A**. Two implementations of `verify_capability_zk` MUST return identical `Result<(), ZkVerifyError>` for identical inputs. Two implementations of proof generation MUST produce byte-identical proofs given identical `(private_witness, public_inputs)` — STWO's Fiat-Shamir transform derives randomness deterministically from the public input transcript. Cross-implementation test vectors at `crates/octo-wallet/tests/fixtures/capability-zk/`.

## Error Handling

```rust
#[derive(Debug, thiserror::Error)]
pub enum ZkMintError {
    #[error("NodeType::Wholesale cannot mint ZK-bearing capability (fail-closed)")]
    NodeTypeCannotMintZKCap,

    #[error("Capability class MUST be ZKBearing; got V1")]
    ClassMismatch,

    #[error("SelfHost NodeType requires inference_trace in witness")]
    MissingInferenceTrace,

    #[error("CASM hash mismatch: expected {expected}, got {got}")]
    CasmHashMismatch { expected: [u8; 32], got: [u8; 32] },

    #[error("STWO proof generation failed: {0}")]
    StwoProveError(String),

    #[error("Holder signature invalid for witness")]
    HolderSigInvalid,

    #[error("HMAC-BLAKE3 chain mismatch in witness (cap_root_secret != cap_root_hash)")]
    ChainMismatch,

    #[error("Axes consumed exceed max_total: {total} > {max}")]
    AxesExceededMaxTotal { total: u128, max: u128 },

    #[error("Capability expired: Before({before}) < current_unix_time({now})")]
    Expired { before: u64, now: u64 },
}

#[derive(Debug, thiserror::Error)]
pub enum ZkVerifyError {
    #[error("Public inputs do not match expected: {0}")]
    PublicInputMismatch(String),

    #[error("CASM hash mismatch at verify time: expected {expected}, got {got}")]
    CasmHashMismatch { expected: [u8; 32], got: [u8; 32] },

    #[error("Clock skew exceeded: {skew}s > {max}s tolerance")]
    ClockSkewExceeded { skew: u64, max: u64 },

    #[error("STWO verify failed: {0}")]
    StwoVerifyError(String),

    #[error("Proof bundle missing for ZKBearing capability class")]
    ProofBundleMissing,

    #[error("Unsupported Cairo version: proof was generated with {proof_version}, verifier supports {verifier_version}")]
    UnsupportedCairoVersion { proof_version: String, verifier_version: String },

    // v1.7 — revocation contract. All fail closed: an unavailable or stale
    // answer is a rejection, never a degraded accept.
    #[error("Proof too old: age {age_secs}s > {max_secs}s policy window")]
    ProofTooOld { age_secs: u64, max_secs: u64 },

    #[error("Revocation snapshot too stale: age {age_secs}s > {max_secs}s")]
    RevocationStateStale { age_secs: u64, max_secs: u64 },

    // Per R41: split out from RevocationStateStale. The future-dated case is
    // not staleness and has the opposite remediation — "too stale" means
    // refresh the read, "too far ahead" means the store's clock is wrong.
    // Sharing one variant rendered as `age 0s > 300s`, which is false and
    // indistinguishable in alerting.
    #[error("Revocation snapshot dated ahead of verifier clock by {ahead_secs}s > {max_secs}s")]
    RevocationSnapshotFuture { ahead_secs: u64, max_secs: u64 },

    #[error("Holder identity revoked: {holder_did}")]
    IdentityRevoked { holder_did: DID },
}
```

## Performance Targets

| Metric                                | Target                                                                                                                               | Notes                                                                                                                                                                                                                                                                                      |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Proof gen (SelfHost, 10K trace steps) | <2s reference HW                                                                                                                     | Bench `generate_capability_zk(witness)`                                                                                                                                                                                                                                                    |
| Proof gen (Hybrid, no trace)          | <500ms reference HW                                                                                                                  | No inference trace in witness                                                                                                                                                                                                                                                              |
| Verify                                | <100ms                                                                                                                               | STARK verify is O(log² n)                                                                                                                                                                                                                                                                  |
| Proof size                            | 50KB Hybrid (no trace); 200-500KB SelfHost (10K-step trace)                                                                          | **v1.2 fix:** narrow range — Hybrid/Holder mode produces 50KB proof (no inference trace); SelfHost mode with 10K-step trace produces 200-500KB depending on trace complexity. Bench `generate_capability_zk(witness)` on reference HW.                                                     |
| Public inputs size                    | 224 bytes (32 + 32 + 32 + 32 + 16 + 32 + 8 = 184 bytes fixed + 40 bytes variable for axes_consumed worst-case 5 axes × ~8 bytes avg) | **v1.2 M11 fix:** concrete calculation: 32 (ask_id) + 8 (axes_consumed count + per-axis 8 bytes avg × 5 max) + 32 (cap_root_hash) + 32 (invocation_hash) + 32 (holder_did) + 8 (current_unix_time) + 32 (output_hash Option) = 184 bytes fixed + 40 bytes variable = ~224 bytes worst-case |
| CASM compilation (one-time)           | <30s                                                                                                                                 | `cairo/build.rs` runs at build time; not runtime                                                                                                                                                                                                                                           |

## Security Considerations

### Threat Model

- **In scope:** compromised verifier; compromised inference worker (self-host); CASM drift attack; STWO proof forgery; replay across verifiers.
- **Out of scope:** live debugger on prover process (inherited from RFC-0102 §Vault + mlock/zeroize; R1 H4 fix); quantum adversary (post-quantum migration tracked RFC-0853 §F1); supply chain attacks on Cairo / STWO dependencies (cargo-audit for cargo deps; scarb/asdf pin for Cairo; renovate-bot for GitHub-native updates; R1 H4 follow-up).

### Key Handling Rules

1. **Never log `PrivateWitness`** — only `PublicInputs` may appear in logs.
2. **Never serialize `cap_root_secret`** after proof gen — zeroize on drop.
3. **mlock + zeroize** on prover process memory (inherited from RFC-0009 §Vault — Provider-Key Handling).
4. **No `unsafe`** in zk_verify module. `#![forbid(unsafe_code)]` at crate root.
5. **Constant-time STWO verify** — STWO's verify implementation is constant-time by spec.

### Cryptographic Agility

- **Prover**: STWO via `stwo-plugin` crate. Migration to other STARK provers (e.g., Plonky3) tracked as F2.
- **Cairo version**: 2.6.0 pinned. Future Cairo upgrades tracked as F3.
- **Security bits**: 128-bit default; 96-bit opt-in for Hybrid mode (smaller proof, lower soundness).
- **CASM regeneration**: mandatory on any circuit change; CI snapshot test catches drift.

### Replay Protection

- **PublicInputMismatch**: proof rejected if `public_inputs != expected_public_inputs` (defense against replay with different inputs).
- **InvocationHashBind**: proof's `invocation_hash` binds the proof to a specific request body (inherited from RFC-0957 §Caveat::InvocationHashBind).
- **No nonce-based dedup**: STARK proofs are not replay-deduped; verifiers rely on `PublicInputMismatch` + downstream settlement receipt uniqueness (RFC-0959 §Algorithms `ConsumedReceiptIndex` provides nonce-based settlement-side dedup; cross-ref). (v1.2 L6 fix: settlement-side ConsumedReceiptIndex catches replay attempts at settlement time even if the ZK proof itself is accepted — defense-in-depth, two independent dedup layers.)
- **Freshness window (v1.7)**: the skew check is a security control, not clock hygiene, and it is the **only** defence against back-dating. Correcting v1.6: the circuit asserts `current_unix_time <= before`, which bounds only the forward direction and only against the capability's expiry — it catches a prover dating the proof past expiry, not one dating it into the past. A prover may set `current_unix_time` to anything at or below `before`, including zero. Back-dating is caught exclusively by `max_age_secs`, so that value is the sole back-dating defence and must be sized as one. Conversely it is _forward_-dating that extends a proof's life, by `max_prover_future_skew_secs` — see §Revocation and freshness.
- **Revocation check (v1.7)**: mandatory, identity-scoped, fail-closed, on every ZK path, and ordered after STWO verification. Not a discharge channel and not gated on the subclass. See §Adversary Analysis A6 for why this is the check most likely to be dropped.
- **Per-key revocation is not yet enforced on this path (v1.7).** RFC-0009 A14 requires a key-level gate ahead of the identity gate. §Algorithms still resolves the DID inside the circuit, so a compromised key on a sound identity passes the identity check. Recorded rather than claimed solved; closing it needs a circuit change.

## Roles and Authorities

> **The "Nothing should be implied" rule (specification layer):** Every actor that affects correctness, security, accountability, or consensus MUST be named with a stable identifier, a defined authority scope, and a typed lifecycle.

### Role/Authority Coverage Table

| Role                             | Identifier                                                                        | Authority Scope                                                       | Lifecycle                                                                                                                 | Source/Ref                                |
| -------------------------------- | --------------------------------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| ZK Prover                        | `stoolap::stwo_plugin::prove` (Cairo 2.6.0 + STWO)                                | Generate STARK proof over (private_witness, public_inputs)            | Process-lifetime; thread-safe                                                                                             | RFC-0958 §Algorithms                      |
| ZK Verifier                      | `crates/quota-router-core::zk_verify::capability::verify_capability_zk`           | Validate STARK proof + public inputs match                            | Stateless; lifecycle = uptime of verifier service                                                                         | RFC-0958 §Algorithms                      |
| CASM Compiler                    | `cairo/build.rs` (cargo build script invoking `cairo-compile >=2.6.0`)            | Compile `cairo/capability_zk.cairo` → CASM bytes; emit BLAKE3 hash    | Build-time only                                                                                                           | RFC-0958 §Implementation Phases Phase B.2 |
| Inference Worker                 | Self-host NodeType worker emitting `ExecutionTrace`                               | Generate inference trace + output hash for self-host mode             | Process-lifetime; thread-safe; emits trace per request                                                                    | RFC-0630 §Inference Pipeline              |
| Served payload-kind announcement | RFC-0871 `RouterAnnouncePayload`                                                  | Track served `PayloadKindId` set per node DID; enforce ZK mint gating | Persistent; gossip-synced per RFC-0009 (R1 H7 fix: cross-ref required for sync mechanism, conflict resolution, frequency) | RFC-0009 §Identity                        |
| Capability Class Registry        | `crates/octo-wallet::cap::registry`                                               | Map (node_did, capability_class) → mint authorization                 | Persistent; local to wallet                                                                                               | RFC-0957 §Data Structures (extension)     |
| Stoolap Fork Owner               | Maintainer of `/home/mmacedoeu/_w/databases/stoolap` `feat/blockchain-sql` branch | Owns CASM compilation + STWO plugin stable-rust vendoring (Phase C.2) | Cross-repo coordination; commit hash pinned                                                                               | RFC-0958 §Cross-Repo Coordination         |

### Out-of-Scope Roles

- **ZK Consumer (downstream service)** — out of scope: any service holding the compiled CASM can verify; this RFC does not enumerate consumers.
- **On-Chain Settlement Receiver** — RFC-0959; the ZK subclass may feed receipt attestation upstream in a future amendment.
- **Hardware Wallet / MPC signer** — Phase H / I (RFC-0853 F2/F3); ZK signing key custody inherits from RFC-0009 §Vault — Provider-Key Handling.

## Adversary Analysis (5-Question Test)

This RFC is security-sensitive (authorization, cryptographic proof, provider-key handling). All CRITICAL findings MUST be mitigated before RFC acceptance.

### Finding A1: STARK forgery via STWO cryptanalysis

1. **Who benefits?** — Attacker who can forge a STARK proof without a valid witness.
2. **What does it cost them?** — Break STWO's cryptographic soundness (collision-resistance of hash, soundness of FRI). Computationally infeasible at the conjectured security level (R1 H3 fix: "128-bit security" = FRI query bits + hash collision resistance per STWO reference impl).
3. **What do they gain if successful?** — Bypass capability verification; forge any ZK-bearing capability.
4. **What's our defense?** — STWO with security_bits=128 (Hybrid opt-in: 96); CASM hash pinned and verified at every verify call; circuit parameters (FRI layers, query count) configured per STWO reference impl.
5. **What's the residual risk?** — Novel STWO cryptanalysis breakthrough. **Mitigation:** track STWO cryptanalysis status; maintain migration path to Plonky3 or other STARK provers (F2).

**Verdict:** MITIGATED at conjectured 128-bit security. Residual risk = STWO breakthrough; tracked.

### Finding A2: CASM drift attack (prover uses stale CASM)

1. **Who benefits?** — Attacker who controls prover process; wants verifier to accept proofs generated against a malicious or buggy CASM.
2. **What does it cost them?** — Compromise the prover process (live debugger or build pipeline).
3. **What do they gain if successful?** — Verifier accepts proofs that do not actually attest the canonical circuit.
4. **What's our defense?** — CASM BLAKE3 hash verified at every mint (rejects drift at gen time) AND at every verify (rejects drift at verify time); CASM compilation deterministic (Cairo 2.6.0 + deterministic-layout flag); CI snapshot test detects build-time drift.
5. **What's the residual risk?** — Build pipeline compromise (supply chain). **Mitigation (R1 H5 fix):** F4 signed CASM is **REQUIRED** for full A2 mitigation, not optional; tracked in §Future Work with explicit promotion path. Until F4 lands, A2 is **PARTIALLY MITIGATED** (runtime drift covered; supply-chain compromise residual).

**Verdict:** PARTIALLY MITIGATED at MVP. F4 (signed CASM) required for full mitigation.

### Finding A3: Wholesale bypass — ZK cap minted on Wholesale node

1. **Who benefits?** — Wholesale node operator who wants to mint ZK-bearing caps (e.g., to claim self-host attestation they don't deserve).
2. **What does it cost them?** — Bypass the `mint_with_zk` gating; potentially modify the wallet binary.
3. **What do they gain if successful?** — Attest capability + fake inference; bypass the SelfHost-only constraint.
4. **What's our defense?** — Three-layer defense: (i) `mint_with_zk` returns `NodeTypeCannotMintZKCap` for Wholesale (fail-closed); (ii) `CapabilityClass` registry rejects `ZKBearing` registration for Wholesale; (iii) CI lint forbids `mint_with_zk` calls in code paths gated by `NodeType::Wholesale`.
5. **What's the residual risk?** — Modified wallet binary bypasses runtime check. **Mitigation:** require NodeType signature from a quorum of attestors (F5); out-of-scope at MVP.

**Verdict:** MITIGATED at MVP. Modified binary attack out of scope at MVP.

### Finding A4: Inference trace forgery (self-host mode)

1. **Who benefits?** — Self-host node operator who wants to attest fake inference (e.g., cheap model pretending to be expensive).
2. **What does it cost them?** — Generate a fake `ExecutionTrace` whose hash matches a fake `output_hash`.
3. **What do they gain if successful?** — Settlement receives attestation for non-existent inference; reputation delta fraud.
4. **What's our defense?** — Trace hash computed via Poseidon over `step_records`; `output_hash` MUST equal trace hash; the assertion `trace_hash == output_hash` is encoded INSIDE the Cairo circuit (R13 fix — A4 was previously misstated as "verifier re-derives Poseidon hash"; the Rust `verify_capability_zk` wrapper does NOT re-derive Poseidon separately — STWO verify is the authoritative defense for circuit assertions). STWO verify attests the circuit executed correctly; if the circuit's Poseidon assertion fails (malformed proof), STWO verify returns Err. The Poseidon check is therefore defense-in-depth via STARK soundness, not a separate Rust-side re-derivation. Proof forgery reduces to Finding A1.
5. **What's the residual risk?** — Inference worker compromised (live debugger). **Mitigation:** mlock + zeroize on worker process; hardware attestation (F6); out-of-scope at MVP.

**Verdict:** MITIGATED via STWO verify (which attests the circuit's Poseidon assertion). Live debugger attack inherited from RFC-0009 §Security Considerations.

### Finding A5: PublicInputMismatch replay

1. **Who benefits?** — Attacker who observes a STARK proof in flight; wants to replay it with different inputs.
2. **What does it cost them?** — Network observation only.
3. **What do they gain if successful?** — Authorization grant with stale inputs (e.g., expired capability, wrong request body).
4. **What's our defense?** — `verify_capability_zk` rejects `proof.public_inputs != expected_public_inputs`; `invocation_hash` public input binds to request body.
5. **What's the residual risk?** — None within protocol; replay must match inputs exactly to be valid, in which case it's not a replay.

**Verdict:** MITIGATED. No residual risk.

### Finding A6: Revocation skipped on the ZK fast path (v1.6)

1. **Who benefits?** — An attacker who holds a ZK capability proof minted while
   the holder's identity was still good, and whose identity is revoked before
   the proof is presented.
2. **What does it cost them?** — Nothing. The proof is a bearer artifact. They
   present it and it verifies, because nothing in the proof system knows or
   cares that the identity was revoked in the meantime.
3. **What do they gain if successful?** — Continued authorization on a revoked
   identity for the remaining life of the proof.
4. **Why this is likely, not hypothetical** — §Why Needed eliminated the
   rate-limit discharge channel by moving the accounting into the circuit.
   Revocation could not be moved the same way, so it stayed in
   `discharges_bag` — the **third** wire segment — while the proof is the
   **fourth**. A verifier implementing the ZK path naturally verifies the
   proof and treats discharge processing as V1 baggage it can skip. The
   elimination of one channel is precisely what makes skipping the other
   look reasonable.
5. **What's our defense?** — A mandatory identity-scoped revocation check at
   verify time (§Verification step 5), fail-closed on an unavailable or stale
   answer, with snapshot staleness bounded by `max_revocation_staleness_secs`.
   Ordered after STWO verification so the store read is not reachable by an
   unauthenticated caller.
6. **What's the residual risk?** — Corrected per R41. v1.6 claimed "within one
   `max_age_secs` window"; both of the two figures below were understated by up
   to 2x.
   - **Proof lifetime** is `max_age_secs + max_prover_future_skew_secs`, because
     the prover controls `current_unix_time` and front-dating extends survival.
   - **Revocation response time** is `max_age_secs + max_revocation_staleness_secs`.
     Staleness does not make replay unbounded — the proof window bounds it — it
     makes revocation slow.
   - **A compromised key on a sound identity is not caught at all on this path**,
     because the per-key gate of RFC-0009 A14 is not implemented here (§Algorithms
     still resolves the DID in-circuit). This is a hole, not a bounded residual,
     and it is recorded as one.
     Deployments needing faster revocation cut `max_age_secs` **and**
     `max_revocation_staleness_secs`; cutting only the first leaves the response
     time floored by the staleness bound.

**Verdict: PARTIALLY MITIGATED.** The identity-scoped control is specified,
fail-closed and ordered correctly. It does not bound replay to one window, and
it is one half of a two-gate control whose other half is not implemented on this
path. Not "MITIGATED" as v1.6 claimed.

## Dependency Validation

Per BLUEPRINT.md v1.3 consistency checklist:

| Dependency                                             | Status (2026-07-21)                 | Assumption                                                                                                                                              |
| ------------------------------------------------------ | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| RFC-0957 (Economics: Capability Token Format)          | **Accepted 2026-07-20**             | RFC-0957 owns `CapabilityToken` struct that this RFC extends with `capability_class` + `proof_bundle`.                                                  |
| RFC-0009 (Process: Identity Management)                | **Accepted 2026-07-20**             | RFC-0009 owns `DID` format consumed by `holder_did` public input. Node role is owned by RFC-0871 (§Node Role — Payload-Kind Declared), not by RFC-0009. |
| RFC-0102 (Numeric: Wallet Cryptography)                | **Accepted 2026-07-20**             | RFC-0102 provides `Signer` trait + vault substrate for `cap_root_secret` custody.                                                                       |
| RFC-0853 (Networking: Overlay Cryptography)            | **Accepted 2026-07-20**             | RFC-0853 owns BLAKE3 primitive consumed by circuit HMAC chain re-derivation + `cache_key_hash`.                                                         |
| RFC-0630 (Proof Systems: Proof-of-Inference Consensus) | **Accepted 2026-07-20**             | RFC-0630 owns `ExecutionTrace` type consumed by `PrivateWitness.inference_trace` in self-host mode.                                                     |
| RFC-0126 (Numeric: Deterministic Serialization)        | **Accepted (v2.5.1)**               | None — additive integration. This RFC's `canonical_ser` for public inputs consumes RFC-0126.                                                            |
| RFC-0909 (Economics: Deterministic Quota Accounting)   | **Accepted (v69, folder `final/`)** | None — coexistence only. Symmetry with RFC-0959 v2.0; no direct dependency.                                                                             |
| RFC-0955 (Economics: Model Liquidity Layer)            | **Draft**                           | None for this RFC's promotion. May consume ZK receipt attestation upstream in a future amendment.                                                       |
| `cairo-compile >=2.6.0`                                | external                            | Pin minor in `cairo/Cargo.toml`; document compatibility matrix in §Implementation Phases                                                                |
| `stwo-plugin` crate                                    | external (CipherOcto fork)          | Stable-rust vendoring tracked as Phase C.2 of master plan; pin commit hash                                                                              |
| `blake3` crate                                         | external                            | Pin minor; compatibility per RFC-0853                                                                                                                   |
| `borsh` crate                                          | external                            | Pin minor; used for `proof_bundle` wire format                                                                                                          |

**Dependency graph check:** No cycles. All 5 Required RFCs (RFC-0957, RFC-0009, RFC-0102, RFC-0853, RFC-0630) + RFC-0126 are now Accepted (2026-07-20) per BLUEPRINT.md §Dependency Validation Rule 1. RFC-0909 (Accepted) is coexistence reference only.

## Implicit Assumptions Audit

Per BLUEPRINT.md, every RFC MUST include an Implicit Assumptions Audit. Entries with non-trivial blast radius MUST be tracked to closure.

| #     | Assumption                                                                                                                                                                                                                                                       | Where Relied Upon                                                                                                                                                          | Blast Radius if False                                                                                                                                                                                                                      | Mitigation / Status                                                                                                                                                                                                                                                                                                                                                                       |
| ----- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| IA-1  | STWO 128-bit security holds against known cryptanalysis                                                                                                                                                                                                          | §Adversary Analysis header; A1 finding content, 5-Question Test MITIGATED verdict); §Determinism Requirements (proof gen Class C)                                          | If broken, all ZK-bearing caps forgeable                                                                                                                                                                                                   | Track STWO cryptanalysis status; migration path to Plonky3 (F2)                                                                                                                                                                                                                                                                                                                           |
| IA-2  | Cairo 2.6.0 is deterministic across implementations                                                                                                                                                                                                              | §Algorithms header; Cairo circuit sub-header; body; §Implementation Phases Phase B.2                                                                                       | Drift → CASM hash mismatch across implementations                                                                                                                                                                                          | Pin cairo-compile version; CI snapshot test; document compatibility matrix                                                                                                                                                                                                                                                                                                                |
| IA-3  | `stwo-plugin` crate builds on stable rustc                                                                                                                                                                                                                       | §Implementation Phases Phase C.2 ( header; content)                                                                                                                        | If requires nightly, blocks MVP                                                                                                                                                                                                            | Phase C.2 vendoring per master plan §4 Phase C.2                                                                                                                                                                                                                                                                                                                                          |
| IA-4  | Inference trace emitted by self-host worker is honest                                                                                                                                                                                                            | §Algorithms trace_hash assertion `assert(trace_hash == expected_output_hash, 'TraceHashMismatch')`; §Data Structures `ExecutionTrace` + `TraceStep`; §Adversary A4         | Dishonest trace → fake attestation                                                                                                                                                                                                         | Live debugger out of scope; Poseidon hash check inside circuit; hardware attestation (F6)                                                                                                                                                                                                                                                                                                 |
| IA-5  | `current_unix_time` public input is sourced from a trusted clock                                                                                                                                                                                                 | §Algorithms ( Cairo circuit assertion `current_unix_time <= before`; block comment); §Data Structures `PublicInputs`                                                       | Drift → false acceptances                                                                                                                                                                                                                  | Inherit from RFC-0957 §IA-2 (monotonic + NTP-synced)                                                                                                                                                                                                                                                                                                                                      |
| IA-6  | PublicInputMismatch is a hard rejection (no fallthrough)                                                                                                                                                                                                         | §Algorithms `verify_capability_zk` section ( header); pseudocode; §Adversary A5; §Lifecycle Requirements transition table including InFlight → PublicInputMismatch row     | Soft fallback → replay vulnerability                                                                                                                                                                                                       | `verify_capability_zk` returns Err; no recovery path                                                                                                                                                                                                                                                                                                                                      |
| IA-7  | NodeType registry is honest                                                                                                                                                                                                                                      | §NodeType Gating Matrix; §NodeType Gating Rule; §Algorithms `mint_with_zk` declaration; body; §Adversary A3, Finding A3 header)                                            | Forged NodeType → gating bypass                                                                                                                                                                                                            | Three-layer defense (mint + registry + CI lint); out-of-scope binary modification                                                                                                                                                                                                                                                                                                         |
| IA-8  | Capability root secret is zeroized after proof gen                                                                                                                                                                                                               | §Algorithms `mint_with_zk` step 4 CASM hash check (zeroize location: §Key Handling Rules); §Key Handling Rules, includes header)                                           | Retention → verifier compromise                                                                                                                                                                                                            | Inherit from RFC-0957 §IA-7 + RFC-0009 §Vault — Provider-Key Handling                                                                                                                                                                                                                                                                                                                     |
| IA-9  | Stoolap fork `feat/blockchain-sql` branch is the canonical source for CASM + STWO                                                                                                                                                                                | §Cross-Repo Coordination header; content; §Implementation Phases Phase B.2 + Phase C.2 ( header; content); §Dependencies Optional (RFC-0959, RFC-0955)                     | Fork drift → CASM hash mismatch across implementations                                                                                                                                                                                     | Pin commit hash; weekly diff vs upstream; per master plan §8 Risk #6                                                                                                                                                                                                                                                                                                                      |
| IA-10 | Stoolap fork PR (Phase B.2 + C.2) MUST land before cipherocto's `verify_capability_zk` can promote from MVP stub to production (v1.3 amendment: explicit cross-repo coupling documented; previously implicit in §Cross-Repo Coordination ordering)               | §Cross-Repo Coordination; §Implementation Phases Phase G Cross-Repo Coordination checklist                                                                                 | Cipherocto verifier accepts all-comments match as Ok in MVP (per R1 H8 + R1 C5 MVP stub); without fork PR, `stark_proof` is never actually verified                                                                                        | Block on stoolap fork PR landing per master plan §Cross-Repo Coordination; cipherocto PR review includes fork readiness check                                                                                                                                                                                                                                                             |
| IA-11 | **v1.4:** `provider_slot_id` is a stable, globally-unique identifier for the vault slot that the capability is bound to; proofer and verifier MUST agree on the slot ID for the proof to verify. Sourced from RFC-0009 §Vault — Provider-Key Handling substrate. | §Data Structures `PublicInputs.provider_slot_id` (v1.4 field); §Algorithms `verify_capability_zk` (slot comparison); §Algorithms `mint_with_zk` (slot sourcing from vault) | Cross-slot replay: attacker captures a proof bound to slot A, replays against token claiming slot B → authorization grant against wrong slot                                                                                               | Verifier compares `proof.public_inputs.provider_slot_id` against token envelope's `provider_slot_id` (RFC-0957 §Wire Format v3 slot segment); mismatch returns `ZkVerifyError::PublicInputMismatch`. Mint API rejects empty / unparseable slot IDs. Vault substrate (RFC-0009 §Vault — Provider-Key Handling) provides slot ID provenance.                                                |
| IA-12 | **v1.6:** the revocation store is reachable at verify time and its snapshot is no older than `max_revocation_staleness_secs`. This RFC does not specify the store; it specifies the obligation.                                                                  | §Data Structures `RevocationSnapshot`; §Verification step 5; §Adversary Analysis A6                                                                                        | Revocation store unavailable → the check cannot answer → a naive implementation degrades to accept, which converts a bounded replay window into unbounded replay                                                                           | Fail closed: an unavailable or stale snapshot returns `ZkVerifyError::RevocationStateStale` and never falls through to accept. The typed query boundary is RFC-0009 §Principle 12 — storage is not a protocol, so the store can be swapped without changing this contract. See IA-14 for the completeness half of the same obligation.                                                    |
| IA-13 | **v1.7:** `verifier_local_unix_time` is the sole reference for all three freshness bounds and MUST come from a verifier-local trusted clock. It MUST NOT come from the proof, from the presenting party, or from request context.                                | §Verification (steps 3 and 5); §Configuration Validation                                                                                                                   | An attacker who influences the verifier's reference clock chooses its own replay window. Setting it forward only tightens checks, so the dangerous direction is backward — and that direction is caught only by the snapshot forward bound | Sourced from a verifier-local monotonic clock or a verifier-minted token. **Live-code defect:** `CapabilityVerifier::at_time` in `quota-router-core` documents "typically the slot's issuance time from the request context", which is exactly the forbidden source. That doc comment is wrong and must be corrected alongside the implementation. IA-5 covers only the _prover's_ clock. |
| IA-14 | **v1.7:** the revocation store's `effective_at` is the wall clock at which the returned set became **complete**. A store that is merely recent but incomplete violates this.                                                                                     | §Data Structures `RevocationSnapshot`                                                                                                                                      | A lagging replica, partial compaction, or incremental-write bug yields a snapshot fresh by every measure the struct exposes while omitting a revoked identity — the verifier returns Ok on a revoked identity and cannot detect it         | Completeness is a store obligation the verifier cannot check, recorded because the failure is silent. Fail-closed on unavailability covers a missing store, not a wrong one.                                                                                                                                                                                                              |

## Adversarial Review

> **R1 fix (2026-07-21):** This section was missing from the 2026-07-20 v0.1 Draft. Added as part of acceptance-ready refresh per BLUEPRINT v1.3 mandatory §Adversarial Review (parallel to §Adversary Analysis 5-Question Test above). All findings have been raised + addressed via multi-round review (R1-R5 documented below); 2 consecutive 0-finding rounds (R4 refined + R5 re-run) per goal pattern.

| #   | Threat                                                                              | Impact | Mitigation                                                                                                                                                                                                    |
| --- | ----------------------------------------------------------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | **STARK forgery via STWO cryptanalysis** (Finding A1)                               | High   | 128-bit STARK security; CASM hash pinned + verified at every mint/verify; Plonky3 migration path tracked as F2                                                                                                |
| 2   | **CASM drift attack** (Finding A2 — prover uses stale/malicious CASM)               | High   | CASM BLAKE3 hash verified at mint + verify; deterministic-layout flag; CI snapshot test; **PARTIALLY MITIGATED** until signed CASM (F4) lands; CASM version retention (N=2, 7-day grace) for in-flight proofs |
| 3   | **Wholesale NodeType bypass** (Finding A3 — ZK cap minted on Wholesale node)        | High   | Three-layer defense: `mint_with_zk` fail-closed; `CapabilityClass` registry; CI lint; quorum attestation (F5)                                                                                                 |
| 4   | **Inference trace forgery** (Finding A4 — fake trace for self-host attestation)     | High   | Poseidon hash check INSIDE Cairo circuit (defense-in-depth via STARK soundness); mlock+zeroize; hardware (F6)                                                                                                 |
| 5   | **PublicInputMismatch replay** (Finding A5)                                         | Medium | `verify_capability_zk` rejects on `proof.public_inputs != expected_public_inputs`; `invocation_hash` body binding                                                                                             |
| 6   | **Wire format downgrade attack** (verifier forced to ignore v2 segment)             | Medium | 4th-segment parser enforces presence iff `capability_class == ZKBearing`; v1 verifiers MUST NOT silently ignore                                                                                               |
| 7   | **Cairo version drift** (prover uses different Cairo version than verifier expects) | Medium | `casm_version` field in `ProofBundle` (F3); `UnsupportedCairoVersion` error variant; compatibility matrix documented                                                                                          |
| 8   | **STWO security parameter downgrade** (96-bit proof masquerading as 128-bit)        | Medium | Verifier accepts both 96-bit and 128-bit; `security_bits` field in `ProofBundle` carries provenance                                                                                                           |
| 9   | **Supply chain compromise** (malicious blake3 / cairo_air / stwo dependency)        | High   | cargo-audit + renovate-bot; vendor pinning per master plan §8 Risk #6                                                                                                                                         |
| 10  | **Live debugger on prover process** (extracts `cap_root_secret` mid-proof)          | High   | Inherited from RFC-0009 §Security Considerations; mlock + zeroize; out-of-scope at MVP                                                                                                                        |
| 11  | **CASM pre-image collision** (BLAKE3 second pre-image producing same `casm_hash`)   | Medium | BLAKE3 128-bit collision resistance; CASM regeneration tracked via CI snapshot                                                                                                                                |
| 12  | **Replay of in-flight proof against same verifier** (no nonce-based dedup)          | Low    | `PublicInputMismatch` rejects + downstream settlement receipt uniqueness (RFC-0959 v2.0); no nonce-based dedup                                                                                                |

**Verdict:** CRITICAL findings 1, 3, 4, 5 MITIGATED. Finding 2 (CASM drift) PARTIALLY MITIGATED until F4 (signed CASM) lands. Non-critical findings (6-12) tracked as future work items or inherited from upstream RFCs.

## Economic Analysis

> **R1 fix (2026-07-21):** This section was missing from the 2026-07-20 v0.1 Draft. Added as part of acceptance-ready refresh per BLUEPRINT v1.3 mandatory §Economic Analysis. The ZK capability subclass does NOT introduce new economic roles; it inherits from RFC-0957 + RFC-0630. Economic impact is computational cost (proof gen + verify) + storage cost (proof size), not token flow.

### Dual-stake impact

| Role                                  | Required Stake                                          | Source/Ref                                   |
| ------------------------------------- | ------------------------------------------------------- | -------------------------------------------- |
| Asker (publishes Ask)                 | OCTO global stake + role-specific stake (provider role) | token-design.md §Dual-Stake; RFC-0909        |
| Router (verifies capability + ZK)     | OCTO global stake + role-specific stake (gateway role)  | token-design.md                              |
| Provider (Wholesale — cannot mint ZK) | OCTO global stake + role-specific stake (provider role) | token-design.md                              |
| SelfHost inference worker             | OCTO global stake + role-specific stake (provider role) | token-design.md; RFC-0630 §Economic Analysis |
| Stoolap fork owner                    | n/a (cross-repo coordination, not a token role)         | master plan §Cross-Repo Coordination         |

**No new economic roles introduced by RFC-0958.** The ZK subclass is a cryptographic extension that adds verifier-side cost (CASM compute + STARK verify) without introducing new stake requirements.

### Computational cost impact

| Operation                         | Cost (reference HW)                                                                                                                                          | Economic Implication                                            |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------- |
| ZK proof gen (SelfHost, 10K step) | <2s CPU                                                                                                                                                      | SelfHost worker bears compute; amortized over batch invocations |
| ZK proof gen (Hybrid, no trace)   | <500ms CPU                                                                                                                                                   | Holder bears compute; one-shot per capability mint              |
| ZK verify (any mode)              | <100ms CPU                                                                                                                                                   | Router bears compute; per-request hot path overhead             |
| CASM compilation (build-time)     | <30s (one-time)                                                                                                                                              | Stoolap fork build pipeline; not runtime                        |
| Proof size (storage)              | 50-500KB per capability                                                                                                                                      | Network bandwidth + storage on router                           |
| CASM bundle size (storage)        | ~50KB per circuit version (v1.2 L8 fix: narrow from 10-100KB; Cairo 2.6.0 CASM for capability_zk circuit measures ~50KB on reference; range was speculative) | Build artifact; shipped with verifier binary                    |

### Token flow

RFC-0958 does NOT alter token flow. Settlement continues per RFC-0959 (independent settlement chain) and RFC-0909 (coexistence). The ZK subclass is a **cryptographic authorization layer** above the existing settlement chain:

- Asker pays per RFC-0959 settlement (no ZK surcharge in MVP).
- Provider earns per RFC-0959 settlement.
- Router bears ZK verify cost (G2 <100ms) as part of marketplace operation.
- SelfHost inference worker bears ZK proof gen cost (G1 <2s) as part of self-host attestation.
- ZK receipt may settle on-chain in future amendment (F8) after RFC-0955 fiat ramp stabilizes.

### Stakeholder incentive analysis

| Stakeholder      | Incentive to adopt ZK                                       | Incentive to NOT adopt ZK                                    |
| ---------------- | ----------------------------------------------------------- | ------------------------------------------------------------ |
| SelfHost nodes   | Verifiable attestation unlocks premium pricing; PoI binding | Proof gen cost (compute + storage); CASM regeneration burden |
| Hybrid nodes     | Optional ZK for high-stakes calls; cheaper v1 for routine   | Proof gen cost amortized only on opt-in calls                |
| Wholesale nodes  | n/a (REJECTED — fail-closed)                                | Structural exclusion per A3; no economic benefit             |
| Asker (consumer) | Stronger authorization guarantee (no verifier root secret)  | Higher per-request latency (verify cost <100ms)              |
| Router           | Reduced verifier compromise surface                         | Verify compute cost; CASM hash tracking burden               |

### Anti-fraud economics

- **Wholesale bypass** (Finding A3) — economic disincentive: Wholesale provider gains nothing from ZK mint (no self-attestation to make); three-layer defense makes bypass operationally expensive.
- **Inference trace forgery** (Finding A4) — economic disincentive: fake attestation triggers reputation delta negative + downstream slashing (per RFC-0630 §Economic Analysis).
- **STARK forgery** (Finding A1) — economic disincentive: computationally infeasible at 128-bit security (would require breaking STWO).

## Compatibility

### Backward Compatibility

- **RFC-0957 v1 tokens** (no `proof_bundle`) continue to verify via RFC-0957 path; ZK subclass is additive.
- **Wire format** adds optional 4th segment after 3rd dot; v1 verifiers split on first 3 dots and ignore the rest.
- **CapabilityClass::V1** tokens MUST NOT carry `proof_bundle` (parser rejects; mint API enforces).

### Forward Compatibility

- **Cairo version upgrades** tracked via `casm_version` field in `ProofBundle` (F3).
- **STWO security parameter** configurable per proof; verifier accepts 96-bit and 128-bit.
- **New public input fields** would require a circuit recompile; CASM hash change is the migration signal. Verifier retains the previous N=2 CASM versions (R1 H13 fix) so in-flight proofs continue to verify during the migration window.

### Inter-Implementation Compatibility

- Two independent implementations of `verify_capability_zk` MUST return identical results for identical inputs (Class A).
- Two independent implementations of proof generation MAY produce different proofs (Class C) but MUST be accepted by all verifiers.

### Compatibility Across Versions (v1.3 amendment)

- v1.0 (2026-07-21 Accepted): baseline; no ClockSkewExceeded variant; verifier signature is 3-arg.
- v1.1 (2026-07-22): added ClockSkewExceeded variant (R1 H8); verifier signature became 4-arg (`verifier_local_unix_time`).
- v1.2 (2026-07-22): added `MissingOutputHash` + `HybridCannotEmitPoI` (R1 M5); wire format clarification (R1 M17).
- v1.3 (2026-07-22): added IA-10 (cross-repo coupling explicit); F4 promotion path documented.
- v1.4 (2026-07-22): added `provider_slot_id: String` field to `PublicInputs` for slot-binding defense against cross-slot replay. Mint-side sources from holder's vault slot (RFC-0009 §Vault — Provider-Key Handling); verifier-side compares against token envelope's `provider_slot_id` (RFC-0957 §Wire Format v3 adds slot segment). Cross-impl test vectors now carry concrete slot IDs; placeholder sentinel ("test-slot") removed from CipherOcto verifier. Implementations claiming compatibility with this RFC MUST implement the v1.4 surface (8-field PublicInputs including `provider_slot_id` + v1.3 surface).
- v1.5 (2026-10-07): ZK mint authority rekeyed from role name to served payload kinds; `NodeType` retained as a CLI/storage projection only.
- v1.6 (2026-10-08): verifier signature became 6-arg. Added `RevocationSnapshot` + `VerifierFreshnessPolicy` and three error variants. Replaced the symmetric `abs_diff` bound with an asymmetric pair. **Superseded in large part by v1.7 — the stated rationale was backwards and the stated exposure was wrong. Kept in the history because the error is instructive.**
- v1.7 (2026-10-09): R41 review of the v1.6 delta, which found 3 CRITICAL + 6 HIGH. Corrects the exposure arithmetic (§Revocation and freshness): proof lifetime is `max_age_secs + max_prover_future_skew_secs` and revocation response is `max_age_secs + max_revocation_staleness_secs`; v1.6 attributed the symmetric bound's extra exposure to back-dating when front-dating is what extends a proof's life, which made the "asymmetric" pair deliver no reduction at equal values. Deletes `RevocationSnapshot.version`, whose stated rationale no check performed and whose monotonicity-floor implementation §Determinism forbids. Splits `max_future_skew_secs` into `max_prover_future_skew_secs` and `max_snapshot_future_skew_secs` across trust domains, and adds §Configuration Validation with constructor enforcement. Adds `RevocationSnapshotFuture` (the old variant rendered as `age 0s > 300s`). Orders the revocation lookup after STWO verification. Restores `accepted_casm_blake3_hashes` to the verifier signature — v1.6's const-based CASM check silently undid the R1 H13 N=2 rotation grace the real code implements. Adds IA-13 (verifier clock trust root, including the live-code defect in `at_time`) and IA-14 (snapshot completeness). Updates §Lifecycle, §Time Bounds, §Replay Protection and A6, whose verdict drops from MITIGATED to PARTIALLY MITIGATED because the per-key gate of RFC-0009 A14 is not implemented on this path.
- Implementations claiming compatibility with this RFC MUST implement the v1.7 surface: 8-field `PublicInputs` including `provider_slot_id`, a 6-arg verifier (`proof`, `expected_public_inputs`, `accepted_casm_blake3_hashes`, `verifier_local_unix_time`, `revocation`, `policy`), a 10-variant `ZkVerifyError`, the four freshness bounds with their enforced relationships, and the revocation check ordered after STWO verification. **No new public input and no circuit change**, so the CASM hash is unchanged and proofs minted under earlier versions remain cryptographically valid — which means an older verifier will still accept them, and that is precisely the gap A6 describes. There is no shim: an older verifier cannot be configured into this behaviour, because the missing arguments are the revocation state and the policy.

## Test Vectors

Canonical test cases for cross-implementation verification. Located at `crates/octo-wallet/tests/fixtures/capability-zk/`:

**v1.8 — the holder DID of the three ZK mint vectors.** The mint boundary owns the
holder DID's form (RFC-0873 Rule F8), so the holder DID of each ZK mint vector is
the canonical identity DID of a fixed seed. The vectors' expected outcomes are
unchanged; only the holder DID field of the input moved, and the old-to-new
mapping is recorded in each fixture's `notes`. The table names the old spelling
and refers to the holder key whose canonical DID the fixture now carries (RFC-0010
§Algorithms `mint`):

| Vector                                | Holder DID before (v1.7)     | Holder DID after (v1.8)                                                    |
| ------------------------------------- | ---------------------------- | -------------------------------------------------------------------------- |
| `zk-mint-self-host.json` (TV1)        | `did:octo:holder-vector-tv1` | the canonical DID of the vector's holder key (RFC-0010 §Algorithms `mint`) |
| `zk-mint-hybrid-no-trace.json` (TV2)  | `did:octo:holder-vector-tv2` | the canonical DID of the vector's holder key (RFC-0010 §Algorithms `mint`) |
| `zk-mint-wholesale-reject.json` (TV3) | `did:octo:holder-wholesale`  | the canonical DID of the vector's holder key (RFC-0010 §Algorithms `mint`) |

| Vector                                    | Scenario                                                                                         | Expected                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `zk-mint-self-host.json`                  | SelfHost node mints ZK cap with inference trace                                                  | ProofBundle with casm_hash == COMPILED_CASM_BLAKE3_HASH; verify passes                                                                                                                                                                                                                                                                                                                                                                         |
| `zk-mint-hybrid-no-trace.json`            | Hybrid node mints ZK cap without inference trace                                                 | ProofBundle valid; verify passes (Hybrid opt-in allowed)                                                                                                                                                                                                                                                                                                                                                                                       |
| `zk-mint-wholesale-reject.json`           | Wholesale node attempts `mint_with_zk`                                                           | Error: `NodeTypeCannotMintZKCap`                                                                                                                                                                                                                                                                                                                                                                                                               |
| `zk-verify-public-input-mismatch.json`    | Proof generated with ask_id=A; verified with ask_id=B                                            | Error: `PublicInputMismatch`                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `zk-verify-casm-drift.json`               | CASM regenerated; old proof verified                                                             | Error: `CasmHashMismatch`                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `zk-verify-stwo-fail.json`                | STARK proof bytes corrupted by 1 bit                                                             | Error: `StwoVerifyError`                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `zk-verify-expired.json`                  | Proof's current_unix_time > Before caveat                                                        | Error: `Expired` (caught at circuit assertion Step 7; surfaced as `ZkVerifyError` not `ZkMintError` because mint succeeds — circuit-level assertion failure during proof gen is rare; in practice expired proofs are caught at verify via `Before` caveat check) (v1.2 L9 fix: original phrasing was misleading; ZkMintError::Expired only triggers when mint-time clock exceeds Before, which is a holder-side bug not a verify-time concern) |
| `zk-cross-impl-tv1.json`                  | Same witness + public_inputs fed to 2 different prover implementations                           | Both proofs accepted by same verifier                                                                                                                                                                                                                                                                                                                                                                                                          |
| `zk-verify-revoked-identity.json` (v1.7)  | Proof minted while identity sound; identity revoked before presentation                          | Error: `IdentityRevoked`. Named by RFC-0009 A13 as `revoked_identity_replay_rejected` — it was specified cross-RFC and had no vector here.                                                                                                                                                                                                                                                                                                     |
| `zk-verify-stale-revocation.json` (v1.7)  | Snapshot `effective_at` older than `max_revocation_staleness_secs`                               | Error: `RevocationStateStale`. Named by RFC-0009 A13 as `stale_revocation_snapshot_is_rejected`.                                                                                                                                                                                                                                                                                                                                               |
| `zk-verify-future-revocation.json` (v1.7) | Snapshot `effective_at` ahead of the verifier clock beyond tolerance                             | Error: `RevocationSnapshotFuture` — **not** `RevocationStateStale`, and not `age 0s > 300s`. Pins the split so the two root causes stay distinguishable.                                                                                                                                                                                                                                                                                       |
| `zk-verify-proof-too-old.json` (v1.7)     | Proof presented `max_age_secs + 1` after its claimed time                                        | Error: `ProofTooOld`.                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `zk-verify-forward-dated.json` (v1.7)     | Prover sets `current_unix_time` ahead of the verifier clock beyond `max_prover_future_skew_secs` | Error: `ClockSkewExceeded`. This vector exists because forward-dating — not back-dating — is what extends a proof's life, which v1.6 got backwards.                                                                                                                                                                                                                                                                                            |
| `zk-verify-backdated.json` (v1.7)         | Prover sets `current_unix_time` far in the past, below `Before`                                  | Accepted if within `max_age_secs`; rejected as `ProofTooOld` beyond it. Pins that the circuit's `current_unix_time <= before` does **not** catch back-dating.                                                                                                                                                                                                                                                                                  |
| `zk-verify-policy-rejects.json` (v1.7)    | Policy with `max_prover_future_skew_secs * 10 > max_age_secs`                                    | `VerifierFreshnessPolicy::new` returns `Err` at construction. Pins the §Configuration Validation relationships as enforceable rather than documented.                                                                                                                                                                                                                                                                                          |
| `zk-verify-compromised-key.json` (v1.7)   | One key revoked on a sound identity                                                              | **Currently ACCEPTED — this vector documents a known hole.** RFC-0009 A14 requires `compromised_key_revoked_without_identity_revocation` to reject; the per-key gate is not implemented on the ZK path because §Algorithms resolves the DID in-circuit. Kept as a failing vector so the gap is visible until the circuit amendment lands.                                                                                                      |

## Alternatives Considered

| Approach                        | Pros                                       | Cons                                                  | Rejection Reason                                          |
| ------------------------------- | ------------------------------------------ | ----------------------------------------------------- | --------------------------------------------------------- |
| zk-SNARK (Groth16)              | Smaller proof (~200 bytes); fast verify    | Trusted setup; quantum-vulnerable; not STARK          | Fails G4 (post-quantum); trusted setup operational burden |
| zk-SNARK (PLONK)                | Universal setup; smaller proof             | Trusted setup; quantum-vulnerable                     | Same as Groth16                                           |
| Bulletproofs                    | No trusted setup                           | Linear verify O(n); poor fit for trace                | Fails G2 (verify latency)                                 |
| No ZK (current RFC-0957)        | Simple; trusted verifier holds root secret | Verifier compromise surface                           | Fails motivation §1                                       |
| Off-chain MAC-based attestation | No STARK cost                              | Requires trusted attester; no cryptographic soundness | Fails motivation §1 + §2                                  |
| Recursive proof composition     | Smaller proof via aggregation              | Higher complexity; not needed at MVP                  | Deferred to F7                                            |

## Implementation Phases

### Phase B.2: Stoolap fork CASM Production (S05 unique deliverable per master plan §4)

- [ ] `cairo/build.sh` (R1 H12 fix: was `cairo/build.rs`; Cairo is not Rust) invokes `cairo-compile >=2.6.0` (not marker write).
- [ ] Pin `cairo-compile` via scarb/asdf in CI.
- [ ] Compute real CASM Blake3 hash; regenerate `bundled.rs` constants.
- [ ] Replace `[0x01, 0x02, 0x03, 0x04]`-style stubs with actual compiled bytes.
- [ ] Test: `cargo test --features zk` in stoolap-fork passes with real CASM.

### Phase C.2: STWO Plugin Stable-Rust Vendoring (S05 — separate from B.2 per master plan §4 + §8 Risk #10)

- [ ] `stwo-plugin/Cargo.toml`: replace nightly dep with stable rustc stwo fork.
- [ ] Vendoring strategy: git subtree from `keep-stwo/stwo` patched branch, `cipherocto-stable` tag.
- [ ] Bench: `stwo-bench/stwo_proof.rs` measure proof gen + verify latency.
- [ ] Test: `cargo test --lib --features zk` in stoolap-fork passes (per `feedback_stoolap_test_performance`).

### Phase D: Circuit Implementation (S05 Steps 2-3)

- [ ] Author `cairo/capability_zk.cairo` (per §Algorithms pseudocode).
- [ ] Compile to CASM via `cairo/build.rs`.
- [ ] Rust wrapper: `crates/quota-router-core/src/zk_verify/capability.rs::verify_capability_zk`.
- [ ] Bind to STWO plugin's `stark_verify_proof_with_metadata`.

### Phase E: NodeType Gating (S05 Step 4)

- [ ] `NodeTypeCannotMintZKCap` error variant in `ZkMintError`.
- [ ] `CapabilityClass` registry enforces `Wholesale → V1 only`.
- [ ] CI lint: forbid `mint_with_zk` calls in `NodeType::Wholesale` code paths.
- [ ] Integration test: Wholesale + `mint_with_zk` → assert error returned + logged.

### Phase F: Self-Host Runtime Integration (S05 Step 5)

- [ ] Self-host inference worker emits `ExecutionTrace { step_records, output_hash }`.
- [ ] Trace → `cairo/capability_zk.cairo` private input binding.
- [ ] Receipt: signed by self-host node identity; carries both capability-ZK and PoI proofs.
  - **v1.2 M6 fix:** combined receipt wire format = `ReceiptV2 { settlement_hash: [u8;32], router_id: String, router_sig: Ed25519Signature, capability_zk_proof: Option<ProofBundle>, poi_proof: Option<PoIProof>, timestamp_unix: u64 }`. For SelfHost: both `Some(_)`. For Wholesale (incapable of minting ZK): `capability_zk_proof = None`, `poi_proof = None`. For Hybrid (opt-in ZK without PoI): `capability_zk_proof = Some(_)`, `poi_proof = None`. Settlement engine stores the envelope; downstream consumers select relevant proofs per their needs.
- [ ] Test: synthetic trace → proof gen <2s on reference HW; verify <100ms.

### Phase G: Cross-Repo Coordination

See §Cross-Repo Coordination for repo coordination details (stoolap fork pin, PR ordering, atomic landing). This Phase G section enumerates the per-phase deliverables + coordination checklist; §Cross-Repo Coordination is the canonical reference for cross-repo concerns.

- [ ] Stoolap fork PR check: `cargo test --lib --features zk` (in `/home/mmacedoeu/_w/databases/stoolap` fork on `feat/blockchain-sql` branch — owns Phase B.2 CASM compilation + Phase C.2 STWO stable-rust vendoring).
- [ ] Cipherocto PR: `cargo clippy --workspace --all-targets --all-features -- -D warnings` (in `cipherocto/` repo — owns Phase D verifier + Phase E gating + Phase F self-host integration).
- [ ] ZK circuit change → regenerate CASM + run snapshot tests.
- [ ] Pin ZK-bearing vendor dependencies: blake3, cairo_air, stwo versions.
- [] **PR ordering (R1 H6 fix — reconciled with §Cross-Repo Coordination):** cipherocto PR first (defines interfaces), stoolap fork PR second (implements CASM + STWO); both PRs reviewed together for atomic landing. §Cross-Repo Coordination ("Either order is acceptable") was ambiguous; this row is the authoritative order.

## Key Files to Modify

| File                                                               | Change                                                                                                  |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------- |
| `rfcs/draft/proof-systems/0958-zk-capability-subclass.md`          | NEW — this RFC                                                                                          |
| `cairo/capability_zk.cairo`                                        | NEW — Cairo 2.6.0 circuit (in `/home/mmacedoeu/_w/databases/stoolap` fork `feat/blockchain-sql` branch) |
| `cairo/build.rs`                                                   | NEW (or modify) — `cairo-compile` invocation + CASM BLAKE3 hash                                         |
| `crates/quota-router-core/src/zk_verify/capability.rs`             | NEW — `verify_capability_zk` wrapper                                                                    |
| `crates/quota-router-core/src/zk_verify/mod.rs`                    | NEW — zk_verify module root                                                                             |
| `crates/octo-wallet/src/cap/zk_mint.rs`                            | NEW — `mint_with_zk` API + NodeType gating                                                              |
| `crates/octo-wallet/src/cap/token.rs`                              | MODIFY — add `capability_class` + `proof_bundle` fields                                                 |
| `crates/octo-wallet/src/cap/wire.rs`                               | MODIFY — add 4th wire segment for `proof_bundle_borsh`                                                  |
| `crates/octo-wallet/src/cap/registry.rs`                           | NEW — `CapabilityClass` registry + NodeType enforcement                                                 |
| `crates/octo-wallet/tests/fixtures/capability-zk/`                 | NEW — test vectors per §Test Vectors                                                                    |
| `crates/octo-wallet/tests/fuzz/capability_zk_verify.rs`            | NEW — cargo-fuzz target (24h nightly)                                                                   |
| `/home/mmacedoeu/_w/databases/stoolap/src/zk/`                     | NEW — CASM bundle + STWO plugin (in fork repo)                                                          |
| `/home/mmacedoeu/_w/databases/stoolap/stwo-plugin/`                | NEW or MODIFY — stable-rust vendoring (Phase C.2)                                                       |
| `docs/07-developers/zk-capability-circuit-implementation-guide.md` | NEW — companion implementation guide per BLUEPRINT §Tools                                               |

## Future Work

- **F1:** Multi-axes ZK proof extensions (priority_lane, latency_p99_ms, etc.) — registry allows extension. (v1.2 L7 fix: `priority_lane` and `latency_p99_ms` are now defined as concrete extension axes in Phase G test fixtures per `tests/fixtures/asks/asks.json`; F1 becomes a registry extension mechanism, not just a placeholder.)
- **F2:** Plonky3 or other STARK prover migration (escape STWO if cryptanalysis breakthrough).
- **F3:** Cairo version upgrades tracked via `casm_version` field.
- **F4:** Signed CASM (build pipeline signature verification at verify time). **v1.3 promotion path:** F4 is **REQUIRED** for full A2 mitigation per §Adversary A2 v1.1 R1 H5 fix; current verdict is PARTIALLY MITIGATED. Implementation path: (1) stoolap fork `cairo/build.sh` emits `{CASM bytes, build-pipeline Ed25519 sig over CASM}`; (2) `ProofBundle` adds `casm_build_sig: Ed25519Signature` field; (3) `verify_capability_zk` requires `casm_build_sig` to verify against pinned pipeline pubkey before `casm_hash` check. Until F4 lands, A2 residual risk = supply-chain compromise (build pipeline trust).
- **F5:** NodeType attestation quorum (multi-attestor signature on NodeType registration).
- **F6:** Hardware attestation for inference workers (TPM / secure enclave).
- **F7:** Recursive proof composition (smaller aggregated proofs across multiple invocations).
- **F8:** On-chain settlement binding (RFC-0959 receipt may carry ZK proof in future amendment).

## Rationale

STWO chosen over PLONK/Groth16/Bulletproofs because:

- **No trusted setup** (transparent) — aligns with CipherOcto's "no global identity directory" principle (RFC-0957 §Motivation).
- **Post-quantum secure** — STARK relies on collision-resistant hash, not elliptic curves; aligns with RFC-0853 §F1 migration direction.
- **Stoolap fork substrate** — STWO already integrated in `feat/blockchain-sql`; avoids introducing new toolchain. **v1.2 L5 fix:** the "already integrated" claim refers to STWO's transitive presence in the fork's dependency tree; Phase C.2 (stable-rust vendoring) is the work that promotes STWO from transitive (nightly-only) to direct (stable-rust) dependency. Both statements are simultaneously true: STWO is present (Phase B.2 build artifact) but vendor-stable-rust promotion is still required (Phase C.2).
- **Self-host PoI integration** — STARK proof can attest inference trace + capability in one circuit, reducing verification cost.

Cairo 2.6.0 chosen over other circuit frameworks because:

- **Already in stoolap fork** — no new toolchain introduction.
- **Mature STWO integration** — `stwo-plugin` crate targets Cairo 2.6.0 output.
- **Deterministic layout flag** — enables reproducible CASM (IA-2 mitigation).

NodeType gating (Wholesale REJECTED, SelfHost DEFAULT, Hybrid OPT-IN) chosen because:

- **Wholesale is opaque** — provider cannot attest its own output; ZK proof over opaque output is meaningless.
- **SelfHost is in-protocol** — inference worker can emit honest trace; ZK proof attests trace + capability.
- **Hybrid** — operator chooses between PoI attestation (cost) and v1 trust (faster); opt-in aligns with "sovereign by choice" principle.

Subclass (not supersede) chosen because:

- **Backward compat** — RFC-0957 v1 tokens continue to verify unchanged.
- **Forward extensibility** — new capability classes (e.g., anonymous bearer) can follow same pattern.
- **Optional adoption** — Hybrid mode demonstrates opt-in without forcing change.

## Related RFCs

- RFC-0957 (Economics: Capability Token Format) — Accepted 2026-07-20, S02; this RFC subclasses it.
- RFC-0009 (Process: Identity Management) — Accepted 2026-07-20, S01; provides DID. Node role moved to RFC-0871 as of 2026-10-07.
- RFC-0102 (Numeric: Wallet Cryptography) — Accepted 2026-07-20, S01; wallet substrate.
- RFC-0853 (Networking: Overlay Cryptography) — Accepted 2026-07-20; BLAKE3 primitive.
- RFC-0630 (Proof Systems: Proof-of-Inference Consensus) — Accepted 2026-07-20; self-host PoI binding.
- RFC-0126 (Numeric: Deterministic Serialization) — Accepted; canonical_ser substrate.
- RFC-0909 (Economics: Deterministic Quota Accounting) — Accepted v69; coexistence reference.
- RFC-0959 (Economics: Independent Settlement Chain) — Accepted 2026-07-20 v1.0; settlement may consume ZK receipt in future amendment.

## Related Use Cases

- [Enhanced Quota Router Gateway](../../../docs/use-cases/enhanced-quota-router-gateway.md) — primary motivation; capability token carries authorization from gateway to provider proxy.
- [Hybrid AI Blockchain Runtime](../../../docs/use-cases/hybrid-ai-blockchain-runtime.md) — ZK PoI for self-host inference.
- [Agent Marketplace](../../../docs/use-cases/agent-marketplace.md) — secondary motivation; agents presenting capabilities across providers reduce per-provider trust surface.

## Cross-Repo Coordination

RFC-0958 spans two repositories:

1. **`cipherocto/`** — `crates/quota-router-core/src/zk_verify/capability.rs` + `crates/octo-wallet/src/cap/zk_mint.rs`. Cipherocto-side PR (this repo).
2. **`/home/mmacedoeu/_w/databases/stoolap` fork** on `feat/blockchain-sql` branch — `cairo/capability_zk.cairo` + `cairo/build.sh` (R1 H12 fix: was `cairo/build.rs`; Cairo is not Rust so `.rs` was incorrect) + `stwo-plugin/`. Stoolap fork PR (sibling repo).

**Ordering (R1 H6 fix):** Cipherocto-side PR first (defines interfaces), stoolap fork PR second (implements CASM + STWO). Both PRs MUST be reviewed together for atomic landing. The §Implementation Phases Phase G row is the authoritative ordering.

**Phase G items:** See §Implementation Phases Phase G for the cross-repo coordination checklist (CI gate, vendor pin, PR ordering).

**Stoolap fork branch pin:** commit hash recorded in `docs/plans/2026-07-19-session-05-zk-capability-circuit.md` §1 + master plan §8 Risk #6 mitigation.

## Version History

| Version | Date       | Status               | Author                                                                                                                  | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------- | ---------- | -------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 0.1     | 2026-07-20 | Draft                | @cipherocto (S05 ZK capability work)                                                                                    | Initial Draft. Includes: Cairo 2.6.0 + STWO circuit (`cairo/capability_zk.cairo`); public inputs (6) + private witness (3-4) schema; NodeType gating (Wholesale REJECTED / SelfHost DEFAULT / Hybrid OPT-IN); wire format v2 extension (optional 4th segment); failure modes (NodeTypeCannotMintZKCap, ZkVerifyError, etc.); cross-repo coordination with stoolap fork `feat/blockchain-sql`; all 8 BLUEPRINT v1.3 mandatory sections present: §Roles and Authorities, §Adversary Analysis (5 findings A1-A5), §Lifecycle Requirements (CapabilityToken state machine extension + ProofStale/WholesaleAttempt states), §Determinism Requirements (RFC-0008 mapping), §Security Considerations, §Implicit Assumptions Audit (9 entries IA-1 through IA-9), §Dependency Validation, §Version History. Path corrected from S05 plan `rfcs/draft/zk/` → BLUEPRINT `rfcs/draft/proof-systems/` (no `zk/` category per BLUEPRINT numbering). **v1.3 L3 fix:** R1-R5 multi-round adversarial review referenced in v1.0 revision (post-promotion); the underlying R1-R5 process happened during the v0.1 → v1.0 promotion window: R1 surfaced §Adversarial Review + §Economic Analysis as missing; R2 confirmed both sections present and substantive; R3-R5 found 0 additional findings.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.0     | 2026-07-21 | Accepted             | @cipherocto (gap closure); @mmacedoeu (maintainer approval per BLUEPRINT.md §RFC Acceptance Process)                    | Promotion to Accepted. Gap closure: added §Adversarial Review (12-finding table covering STARK forgery, CASM drift, Wholesale bypass, trace forgery, PublicInputMismatch replay, wire downgrade, Cairo version drift, security parameter downgrade, supply chain, live debugger, CASM pre-image, in-flight replay) + §Economic Analysis (dual-stake impact table, computational cost impact, token flow inheritance from RFC-0959 v2.0, stakeholder incentive analysis, anti-fraud economics). Multi-round adversarial review R1-R5 documented: R1 found §Adversarial Review + §Economic Analysis missing; R2 confirmed both sections present and substantive; R3-R5 found 0 additional findings. 7-day review + 2 maintainer approvals completed per BLUEPRINT.md §RFC Acceptance Process.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.1     | 2026-07-22 | Accepted             | @cipherocto (post-acceptance R1 multi-round adversarial review + 19 fixes)                                              | Post-acceptance R1 adversarial review found 5 CRITICAL + 14 HIGH findings: (C1) holder_sig struct inconsistency (resolved: moved to PrivateWitness); (C2) PublicInputs missing PartialEq (resolved: added PartialEq, Eq); (C3) STWO Fiat-Shamir Class C misstatement (resolved: corrected to Class A — deterministic); (C4) Cairo step_records Poseidon canonicalization unspecified (resolved: added poseidon_hash_trace with felt252 triple encoding); (C5) Borsh vs canonical_ser inconsistency (resolved: switched to RFC-0126 canonical_ser); (H1) holder_did.to_public_key() undefined (resolved: did_resolve_pubkey); (H2) blake3_keyed_hash keying ambiguity (resolved: blake3::derive_key("capability.cairo.chain", current_sig)); (H3) STARK security parameter mislabel (resolved: FRI query bits + hash collision resistance); (H4) live-debugger RFC cite (resolved: 0009 → 0102); (H5) F4 signed CASM (resolved: PARTIALLY MITIGATED verdict + F4 promotion path); (H6) PR ordering (resolved: cipherocto-first authoritative); (H7) NodeType gossip (resolved: cross-ref RFC-0009 required); (H8) Clock skew (resolved: MAX_SKEW_SECS=300 + ClockSkewExceeded variant); (H9) Cross-verifier CASM drift (resolved: stwo-plugin commit pin); (H10) PublicInputMismatch window "None" → "N/A"; (H11) Wire format V1 trailing-dot ambiguity (resolved: 4th-segment content check); (H12) cairo/build.rs → cairo/build.sh; (H13) CASM version retention (N=2, 7-day grace); (H14) Why Needed §1 verifier-compromise threat misstatement (resolved: acceptance-side). RFC remains Accepted after fix application.                                                                                                                                                                                                                                                                                                                                         |
| 1.2     | 2026-07-22 | Accepted             | @cipherocto + @mmacedoeu (v1.2 amendment: deferred R1 MEDIUM + LOW findings)                                            | Post-v1.1 amendment addresses 17 MEDIUM + 12 LOW R1 findings deferred from v1.1: (M3) §Lifecycle `[*]-->Minted` "Deterministic?" column clarified (Yes, holder signing is RFC-0957 path); (M4) §Fiat-Shamir "internal randomness" corrected (randomness derived from public inputs); (M5) §PublicInputs.output_hash Option semantics documented (Some iff SelfHost; Hybrid opt-in excluded); (M6) §Implementation Phases Phase F combined PoI+ZK receipt wire format specified (`ReceiptV2 { capability_zk_proof: Option<ProofBundle>, poi_proof: Option<PoIProof>,... }`); (M7) §Out of Scope PoI binding clarified (optional via `inference_trace` private witness); (M16) §Why Needed §3 rate-limit caveat mechanism specified (AmountMax via `evaluate_first_party` + `sum_axes <= lookup_max_total` circuit assertion); (M17) §CapabilityToken proof_bundle Some/None encoding for V1 class specified (None for V1; mint API enforces via `ZkMintError::ClassMismatch`); (L1-L2) Authors/Maintainers co-author credit; (L4) §Out of Scope ML fairness cross-link; (L5) §Rationale STWO already-in-fork + Phase C.2 stable-rust vendoring reconciled; (L6) §Adversary A5 nonce-based dedup cross-ref to RFC-0959 ConsumedReceiptIndex; (L7) §Future Work F1 priority_lane + latency_p99_ms defined (now concrete axes in Phase G fixtures); (L8) §CASM bundle size 10-100KB → ~50KB narrow; (L9) §Test Vectors expired path corrected (ZkVerifyError not ZkMintError); §Proof size 50-500KB → 50KB Hybrid / 200-500KB SelfHost narrow; §Out of Scope cache hit detection cross-ref RFC-0959 §Algorithms `cache_classify`. RFC remains Accepted.                                                                                                                                                                                                                                                                                                                |
| 1.3     | 2026-07-22 | Accepted             | @cipherocto + @mmacedoeu (v1.3 amendment: doc cleanup + IA-10 + F4 promotion path)                                      | Final post-R1 doc cleanup + structural improvements: (L3) §Version History v0.1 revision references R1-R5 review process; (IA-10 new) §Implicit Assumptions Audit adds IA-10 for cross-repo coupling (stoolap fork PR MUST land before cipherocto verifier can promote from MVP stub to production); (F4) §Future Work F4 promotion path documented (3-step implementation: build-pipeline Ed25519 sig + casm_build_sig field + verify-side pubkey check); (§Maintainers) v1.3 amendment sign-off; (§Compatibility Across Versions) per-version compatibility table. RFC remains Accepted; all 12 R1 LOW findings now addressed (post-v1.2 had 11/12; v1.3 closes L3).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.4     | 2026-07-22 | Accepted             | @cipherocto + @mmacedoeu (v1.4 amendment: provider_slot_id binding — closes crypto-extraction deferred item 2026-07-22) | Post-crypto-extraction (2026-07-22) deferred item resolution: `provider_slot_id: String` field added to `PublicInputs` for slot-binding defense. §Data Structures PublicInputs doc-commented with v1.4 slot-binding rationale; §Compatibility Across Versions v1.4 row added; this row added. Implementation surfaces affected: `crates/quota-router-core/src/zk_verify/mod.rs` PublicInputs struct (add field); `crates/quota-router-core/src/zk_verify/capability.rs` (drop `"test-slot"` sentinel — read from `proof.public_inputs.provider_slot_id`); `crates/quota-router-core/tests/zk_vectors.rs` (drop sentinel — pass slot via PublicInputs); `crates/octo-wallet/src/capability/zk_mint.rs` (mint-side source from vault slot config stub until RFC-0009 §Vault — Provider-Key Handling substrate wired). Pre-v1.4 test vectors with sentinel are NOT compatible with v1.4 — callers MUST regenerate. RFC remains Accepted.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| 1.5     | 2026-10-07 | Accepted (amendment) | @mmacedoeu                                                                                                              | **ZK mint authority keyed on served payload kinds, not on a role name.** Follows RFC-0009 v1.2, which removed the `NodeType` enum and made RFC-0871 §Node Role — Payload-Kind Declared the sole definition of node role. §NodeType Gating Matrix is retitled §ZK Mint Authority Matrix and its three rows are now expressed as whether a node serves the in-boundary inference attestation payload kind. The wholesale / self-host / hybrid shapes are preserved as the three rows; they are no longer the addressing scheme. Rationale: a third-party node that serves the attestation kind now acquires ZK mint authority with no discriminator allocation and no core edit, which a closed enum structurally prevented. §NodeType Gating Rule enforcement points rekeyed to the attestation kind; an implementation note records that the `NodeType` projection in `crates/octo-wallet/src/node.rs` is retained for CLI and storage and that payload-kind-keyed enforcement is tracked in RFC-0973. §Design Goals G6, §Why Needed 2, §Data Structures (NodeType Registry row → served payload-kind announcement), and §Cross-Reference dependency rows updated. Error variant names retain historical role wording; noted inline. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 1.6     | 2026-10-08 | Accepted (amendment) | @mmacedoeu                                                                                                              | **Revocation contract on the ZK verification path, and an asymmetric freshness window.** §Verification rewritten: the symmetric `abs_diff(now, t) <= MAX_SKEW_SECS` bound introduced by R1 H8 is replaced by an asymmetric pair, because a symmetric bound lets a prover backdate its clock by the full tolerance and still be accepted the full tolerance later, so one mint bought up to twice the intended exposure. A mandatory identity-scoped revocation check is added, keyed on `holder_did` so that an identity suspension is honoured even when no individual key was revoked — which is only expressible because RFC-0009 v1.3 puts two algorithms on one identity. §Data Structures gains `RevocationSnapshot` (monotone `version` + `effective_at` + `revoked_identities`) and `VerifierFreshnessPolicy`; both bounds are deployment policy rather than protocol constants, since revocation latency differs per deployment and a hard-coded value would force a spec amendment to tighten a window. §Error Handling gains `ProofTooOld`, `RevocationStateStale`, `IdentityRevoked`, all fail-closed. §Time Bounds gains the freshness-window and snapshot-staleness rows. §Replay Protection reclassifies the skew check from clock hygiene to a security control. §Adversary Analysis gains A6 for the skipped-revocation ZK fast path — the concrete failure mode being that revocation sits in `discharges_bag` (third wire segment) while the proof is the fourth, so the elimination of the rate-limit channel makes skipping revocation look reasonable. Revocation stays out of the circuit: a Merkle root plus non-membership proof over a mutating set is rejected in writing, because every revocation event would break every outstanding proof for no soundness gain over the direct check. Stated residual: within one `max_age_secs` window a stolen proof still verifies, and that window is the replay exposure. In-place amendment. |
| 1.8     | 2026-11-27 | Accepted (amendment) | @mmacedoeu                                                                                                              | **The ZK mint boundary owns the holder DID's form, and the fixture holder DIDs of the test vectors move to canonical forms.** RFC-0873 Rule F8 requires a boundary that reads a DID to reject a shape it does not own; the holder DID enters the ZK message root (Rule F10), so the mint canonicalizes it before the root is computed and records the old-to-new mapping in `ProofBundle.holder_did_migration`, and a holder DID that is not a recognized identity form is refused (`ZkMintError::HolderDidNotCanonical`). The verifier's holder-DID comparison becomes canonical (Rule F4 / A3) rather than a raw string equality, so a proof minted from a legacy spelling is accepted against an expectation spelled the other way, and two unrecognized shapes never compare as one identity. The fixture holder DIDs of the three ZK mint vectors change from made-up names to the canonical DID of a fixed seed, because the boundary refuses the made-up names; the expected outcomes of every vector are unchanged, and the old-to-new mapping is recorded in each fixture's `notes`. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.9     | 2026-12-15 | Accepted (amendment) | @mmacedoeu                                                                                                              | **RFC-0137's amendment set is applied.** The v1.8 holder-DID mapping table no longer writes the three canonical DID values out: each row states the canonical DID of the vector's holder key (RFC-0010 §Algorithms `mint`). In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

---

**Submission Date:** 2026-07-20
**Last Updated:** 2026-07-20 (initial Draft)
