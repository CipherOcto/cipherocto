# RFC-0871 (Networking): Specialized Node Protocol Envelope

> **Status:** Accepted (2026-08-09) — converged after 7-round adversarial review (R1–R7; R7 DRY for session artifacts). All required BLUEPRINT §RFC Process sections present (§Roles and Authorities, §Specification, §Lifecycle Requirements, §Determinism Requirements, §RFC-0008 Execution Class Mapping, §Implicit Assumptions Audit, §Security Considerations, §Adversary Analysis A1–A7, §Compatibility, §Test Vectors TV1–TV8, §Alternatives Considered, §Implementation Phases 1–5, §Future Work, §Version History, §Related RFCs).
> **Author:** @cipherocto + @mmacedoeu
> **Input research:** `docs/research/2026-08-08-specialized-node-protocol-research.md`
> **Input use case:** `docs/use-cases/wallet-as-specialized-node.md`
> **Review model:** Multi-round adversarial review per BLUEPRINT §RFC Process; reference RFC-0969/0970/0971 batch (R28–R64). RFC-0871 converged in R1–R7 (2026-08-08).

## Status

Accepted (2026-08-09) — design lineage captured in `docs/research/2026-08-08-specialized-node-protocol-research.md` and use case `docs/use-cases/wallet-as-specialized-node.md`. Promoted from Draft after 7-round adversarial review per BLUEPRINT §RFC Process (R7 = DRY). 6 refactor missions filed (see §Implementation Phases). Cross-RFC Consistency Checklist verified (shared types, DAG dependencies, dual-stake model, execution class mapping, section references).

## Authors

- Author: @cipherocto
- Contributor: @mmacedoeu

## Maintainers

- Maintainer: @mmacedoeu

## Summary

Define a uniform typed-message envelope (`NodeEnvelope`) that any CipherOcto specialized node — quota router, identity resolver, reputation anchor, capability issuer, market node, **wallet**, future governance node, future oracle node — uses to communicate over the existing `octo-transport::NodeTransport` mesh. The envelope is DID-bound (`from_did: did:octo:z<base58btc>` per RFC-0010), typed via a 128-bit `payload_kind` UUID (RFC-0965 caveat discriminator pattern, 16 bytes instead of 1), authorized via `Vec<Authorization>` (signature / capability token / ZK proof / threshold signature / raw escape hatch), and protected against replay via `envelope_id` + `nonce` + `expires_at_unix_ms`.

The envelope replaces ad-hoc per-node wire formats with a single canonical shape. New node types and new payload kinds are allocated via RFC without modifying existing code. The wallet becomes a first-class network participant — capable of being deployed on a hardware device (Ledger, YubiHSM) communicating via BLE / USB / in-process transport.

## Dependencies

**Requires:**

- RFC-0009 — Identity substrate, DID format
- RFC-0010 — Canonical DID codec, `crates/octo-ident::DidCodec` trait
- RFC-0126 — Canonical serialization
- RFC-0853 — BLAKE3 primitive source
- RFC-0862 — Atomic transaction + gossip substrate
- RFC-0870 — Distributed quota router network (reference specialized node pattern)
- RFC-0957 — Capability token format (macaroon)
- RFC-0957-A1 — `HolderRegistry` (capability substrate)
- RFC-0959 — Ask settlement chain (MicroOCTO_W)
- RFC-0964 — Constraint encoding
- RFC-0965 — Capability extension format (caveat discriminator pattern)
- RFC-0970 — Forwarding-hop auth (TTL millisecond resolution)
- RFC-0008 — Execution class taxonomy (A/B/C). Status: Planned. **Assumption noted**: this RFC's §RFC-0008 Execution Class Mapping section depends on RFC-0008 reaching Accepted. If RFC-0008 is rejected or its taxonomy diverges, the class mapping must be self-contained and §RFC-0008 Execution Class Mapping must be renamed.

**Optional (cross-references):**

- RFC-0903 — Virtual API key system (bearer path coexists)
- RFC-0958 — ZK capability subclass (authorization via ZK proof)
- RFC-0968 — Reputation persistence (reputation node follows this pattern)
- RFC-0969 — Dual pipeline authorization (gateway authenticator discussion)
- RFC-0971 — Destination-node role consolidation

> **Dependency Validation Rules:**
>
> 1. Dependencies MUST form a DAG (no cycles): ✓ for Accepted deps. RFC-0008 dependency recorded with assumption above.
> 2. All "Requires" RFCs MUST be listed as mission prerequisites (Mission creation in S5 enforces this)
> 3. Optional dependencies MUST be documented separately from required: ✓
> 4. Dependencies on "Planned" RFCs MUST note the assumption they will be Accepted: see RFC-0008 note above.

## Design Goals

| Goal | Target                                                                  | Metric                                                                                                                          |
| ---- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| G1   | No central `NodeType` enum constraining future nodes                    | Adding a new node type = new RFC + new `payload_kind` UUIDs + new `NetworkReceiver` impl. No `octo-transport` changes.          |
| G2   | No central `PayloadKind` enum constraining payload kinds                | 128-bit `PayloadKindId` UUID, RFC-allocated ranges + Raw escape hatch                                                           |
| G3   | No central `Authorization` enum without escape hatch                    | `Authorization` enum has `Raw { discriminator: [u8;16], body: Vec<u8> }` variant for future types                               |
| G4   | All identity-bearing fields carry exactly one specified form (RFC-0872) | 100% of `from_did` fields validated via `octo_ident::CanonicalCodec::parse()`; the form each field carries is fixed by RFC-0872 |
| G5   | Capability IS an authorization                                          | `Authorization::Capability(token)` variant; composition via `Vec<Authorization>`                                                |
| G6   | Replay defense + TTL                                                    | `envelope_id` uniqueness + `nonce` per sender + `expires_at_unix_ms` TTL (millisecond)                                          |
| G7   | Per-extension crate model                                               | New capability type = own crate, registers via plugin. Wallet core unchanged.                                                   |
| G8   | Wallet as specialized node                                              | Wallet signs via `HsmAdapter`. `IdentityKey::sign()` routes through HSM. Hardware wallets supported.                            |
| G9   | Wallet depends on storage = 0                                           | Wallet asks nodes via envelope. Node answers. No `quota-router-storage` import in `octo-wallet`.                                |
| G10  | Backward compatibility                                                  | Adding payload_kind UUID = additive. Old nodes fail-closed on unknown kinds (RFC-0965 §3.2).                                    |

## Motivation

CipherOcto's mesh today has one specialized node type: the Quota Router (RFC-0870). Identity resolution, reputation anchoring, capability issuance, and market settlement each have RFCs but no shared envelope — each would re-invent its own wire format.

Concrete gap: `GatewayAuthenticator` at `crates/octo-wallet/src/capability/gateway_authenticator.rs` (orphan substrate, no production caller) co-locates with `quota-router-core::proxy::handle_request` doing its own inline Bearer strip (RFC-0969 amendment `missions/claimed/0969-a-gateway-relocation.md` closes this gap). The two are unrelated — no shared envelope.

Concrete gap: `IdentityKey::sign` in `crates/octo-wallet/src/identity.rs` calls `ed25519_dalek::SigningKey::from_bytes(...).sign(...)` directly — bypassing the `HsmAdapter` trait at `crates/octo-wallet/src/hsm.rs`. Hardware wallets (`LedgerSigner`) cannot sign capability tokens today. Mission `missions/claimed/0009-a-hsm-routing.md` closes this gap.

Concrete gap: `AudienceId::from_str` in `crates/octo-wallet/src/identity.rs` accepts any non-empty string (per RFC-0010 critique). Wallet DOES NOT validate canonical DID format. RFC-0010 already ratifies the codec; wallet integration is missing. Mission `missions/claimed/0010-d-wallet-audience-validation.md` closes this gap.

These gaps are symptoms of a missing layer: the **specialized node protocol envelope**. This RFC defines it.

## Roles and Authorities

### Role/Authority Coverage Table

| Role              | Identifier                   | Authority Scope                                             | Lifecycle                                  | Source/Ref         |
| ----------------- | ---------------------------- | ----------------------------------------------------------- | ------------------------------------------ | ------------------ |
| Wallet holder     | `IdentityKey` (Ed25519)      | sign payloads, mint capabilities, attenuate capabilities    | persistent across rotations                | RFC-0009 §Identity |
| Wallet device     | `HsmAdapter` impl            | private-key custody (in-memory / Ledger / YubiHSM / TEE)    | device-bound                               | RFC-0853 §F2       |
| Specialized node  | `NodeEnvelope` handler       | dispatch payload_kind → business logic                      | bound to node deployment                   | RFC-0870           |
| Capability issuer | `CapabilityToken::mint`      | issue capabilities with caveats                             | persistent (capabilities outlive issuance) | RFC-0957-A1        |
| Mesh              | `NodeTransport`              | route envelopes to peers, dispatch to receivers             | per-deployment                             | octo-transport     |
| Quota router      | `QuotaRouterNode`            | forward requests, settle inference                          | bound to node                              | RFC-0870           |
| Identity resolver | `IdentityResolver` (NEW)     | resolve DID → DID Document                                  | stateless function                         | RFC-0009           |
| Reputation anchor | `ReputationAnchorNode` (NEW) | anchor reputation batches, gossip events                    | bound to node                              | RFC-0968           |
| Wallet node       | `WalletNode` (NEW)           | sign payloads, mint capabilities, advertise crypto services | bound to node                              | This RFC           |

### Stateful actors

- `WalletNode` — owns `IdentityKey` + `HsmAdapter`, registers `NetworkReceiver` impl, advertises payload kinds via `RouterAnnouncePayload`
- `QuotaRouterNode` — existing (RFC-0870); extended to use the new envelope
- `IdentityResolverNode` — new; stateless resolver that responds to `IdentityResolveDid` payload
- `ReputationAnchorNode` — new; substrate in `crates/octo-reputation/`, network-wired via envelope

### Node Role — Payload-Kind Declared (v1.1 amendment, 2026-10-07)

**This section is the sole normative definition of node role.** RFC-0009 §Node
previously carried a `NodeType { Wholesale, SelfHost, Hybrid }` enum; that
taxonomy is removed from RFC-0009 and is not restated here, because this
RFC's own design goal G1 forbids a central `NodeType` enum (§Alternatives
Considered records it as REJECTED: "Upgrade-hostile. Adds churn on every new
node").

Nodes are extended by third parties, so node role is an open set, not a
closed one.

**Role derivation.** A node's role IS the set of `PayloadKindId` UUIDs it
serves, returned by `SpecializedNode::served_payload_kinds()`. There is no
separate role identifier to allocate, collide with, version, or revoke.

**Authority derives from served kinds, it is not asserted.** A node holds
exactly the authority its served payload kinds confer. RFC-0958 §NodeType
Gating Matrix keys its ZK-mint rule off the in-boundary inference attestation
payload kind rather than a role name, so a third-party node that serves the
attestation kinds acquires the corresponding authority without any core
change and without a discriminator being allocated for it.

**Discovery.** Peers learn a node's role from its `RouterAnnouncePayload`. The
announce carries the node's served payload kinds directly, in
`served_payload_kinds`; peers cache the announcement against those kinds. An
announcement is authoritative only when signed by a trusted issuer for the
declared payload kinds; otherwise it is advisory.

**Announce transport.** Every node namespace allocates its own announce
payload kind, and an announce travels under that kind. An announce MUST NOT
travel under a _service_ kind: a receiver could not distinguish an announce
from a request for that service, and the announce would be unroutable. The
announce body is borsh-encoded and the carrying envelope is signed, carries a
content-derived nonce, and carries a real TTL.

**Fail-closed.** A payload kind a receiver does not serve is rejected, not
ignored (§Adversary Analysis A5). A node therefore cannot gain capability by
announcing kinds it does not implement.

**Derived view, not a wire type.** `NodeType` remains available in CLI
operators, storage records, and operator tooling as a _computed_ projection of
the served payload kinds. It is NOT a wire discriminator and MUST NOT be used
as an authorization input: any protocol rule keyed on a role NAME re-imposes
the central-enum constraint this RFC removed. Protocol rules key on payload
kinds; role names are for humans and for storage layout.

## Specification

### System Architecture

```
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 0 — Crypto primitives (decades-stable)                         │
│   ed25519-dalek, x25519-dalek, blake3, hkdf, chacha20-poly1305        │
└──────────────────────────────────────────────────────────────────────┘
                                ↓
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 1 — Years-stable core                                          │
│   octo-ident (DID codec), octo-transport (NodeTransport),            │
│   cipherocto-encoding, octo-cable (BLE/Noise/Tunnel)                 │
│   octo-wallet (identity, hsm, capability types core)                 │
└──────────────────────────────────────────────────────────────────────┘
                                ↓
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 2 — Specialized nodes (per-RFC)                                │
│   octo-quota-router (RFC-0870), octo-identity-resolver (NEW),        │
│   octo-reputation-anchor (RFC-0968), octo-issuer (RFC-0957-A1),      │
│   octo-market (RFC-0959-A1), octo-wallet-node (NEW)                  │
└──────────────────────────────────────────────────────────────────────┘
                                ↓
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 3 — Adapters per protocol (each adapter = own crate)           │
│   crates/octo-adapter-{tcp,quic,udp,bluetooth,webrtc,usb,...}        │
└──────────────────────────────────────────────────────────────────────┘
                                ↓
┌──────────────────────────────────────────────────────────────────────┐
│ Layer 4 — Capability extensions (each extension = own crate)         │
│   crates/octo-cap-{macaroon,zk,federation,time-lock,threshold-mpc}   │
│   crates/octo-cap-<user-extension>/                                  │
└──────────────────────────────────────────────────────────────────────┘
```

### Data Structures

```rust
// crates/octo-protocol/src/envelope.rs (NEW crate, Layer 1 stable)

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeEnvelope {
    /// BLAKE3-256 hash of canonical_ser(all other fields). Replay defense.
    pub envelope_id: [u8; 32],
    /// Sender identity DID.
    ///
    /// **Form (RFC-0872):** the signature-form DID —
    /// `did:octo:z<base58btc(public_key)>` — because
    /// `verify_authorization_signature` recovers the Ed25519 verifying key
    /// from this field's 32-byte payload. The RFC-0010 canonical DID is a
    /// hash of the key and does not verify here.
    ///
    /// Validated via octo_ident::CanonicalCodec::parse(), which accepts
    /// both DID forms and therefore cannot distinguish them.
    pub from_did: WireDid,
    /// Recipient reference.
    pub to_node_id: RecipientRef,
    /// Payload discriminator (128-bit UUID, RFC-allocated).
    pub payload_kind: PayloadKindId,
    /// Borsh-encoded payload body.
    pub payload: Vec<u8>,
    /// Authorization(s). Capability IS one.
    pub authorization: Vec<Authorization>,
    /// Per-sender unique nonce.
    ///
    /// **Derivation (RFC-0872):** two derivations, one per path. A
    /// *request* uses a per-sender counter (`next_nonce()`); a *response*
    /// uses the content-derived nonce RFC-0872 §Algorithms (A5) specifies.
    /// Both are unique per sender; they are not the same rule.
    pub nonce: [u8; 32],
    /// TTL in unix milliseconds (RFC-0970 §TV11).
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RecipientRef {
    Direct([u8; 32]),       // specific node id
    Domain(WireDid),        // any node serving a given DID's domain
    Broadcast,              // mesh-broadcast
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PayloadKindId([u8; 16]);  // 128-bit UUID

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Authorization {
    /// Ed25519 signature over (envelope_id, from_did, payload).
    Signature { signer_did: WireDid, sig: Ed25519Signature },
    /// RFC-0957 capability token. Caveats gate what payload can do.
    Capability(CapabilityToken),
    /// RFC-0958 ZK proof bundle.
    Proof(ProofBundle),
    /// Threshold signature (BLS or equivalent).
    ThresholdSignature { signers: Vec<WireDid>, sig: BlsSignature },
    /// Escape hatch for unknown future authorization types.
    Raw { discriminator: [u8; 16], body: Vec<u8> },
}
```

### Algorithms

**Envelope send:**

1. Build envelope with `from_did` = the sender's **signature-form DID**
   (`did:octo:z<base58btc(public_key)>`, RFC-0872) — not the RFC-0010
   canonical DID, which is a hash of the key and does not verify. The
   canonical DID is the operator-facing form and travels in
   `RecipientRef::Domain`.
2. Compute `envelope_id = BLAKE3-256(canonical_ser(envelope_without_id))`
3. Compute signature preimage: `preimage = blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE", envelope_id || from_did_wire || payload).as_bytes()` (32 bytes, domain-separated). Sign via `HsmAdapter::sign(preimage)` → `Authorization::Signature`
4. Set `nonce = wallet.next_nonce()` — the per-sender counter. (The
   _response_ path uses a different derivation; RFC-0872 §Algorithms (A5).)
5. Set `expires_at_unix_ms = clock.now_unix_ms() + TTL` (clock injected; see `Clock Injection` below)
6. Send via `NodeTransport::send_best(envelope_bytes, &send_context)`

**Envelope receive (node-side):**

1. Receive via `NodeTransport::dispatch()` → registered `NetworkReceiver`
2. Validate `from_did` shape via `octo_ident::CanonicalCodec::parse()`
3. Check `envelope_id` uniqueness (replay defense)
4. Check `nonce` per-(sender, node_type) uniqueness within TTL
5. Check `expires_at_unix_ms > clock.now_unix_ms()` (clock injected)
6. For each `Authorization` in `Vec`, dispatch verifier:
   - `Signature` → recompute preimage per step 3 above; `ed25519-dalek::verify(signer_did, preimage, sig)`
   - `Capability` → RFC-0957 verify (caveat check + attenuation invariant)
   - `Proof` → RFC-0958 verify
   - `ThresholdSignature` → BLS verify
   - `Raw` → dispatch to registered raw handler (RFC-allocated)
7. If all verifications pass, dispatch payload to `payload_kind` handler

**Clock Injection** — Both sender (TTL computation) and receiver (TTL enforcement) MUST obtain current time via an injected `Clock` trait (per `octo-protocol::time::Clock`), not via direct `SystemTime::now()` calls. This is required for byte-exact reproducibility of test vectors and for deterministic simulation runs. The production `Clock` impl wraps `SystemTime`; tests use `MockClock { now_unix_ms: <fixed> }`.

### Lifecycle Requirements

#### Specialized Node Lifecycle

```rust
// crates/octo-protocol/src/node.rs (NEW crate)

#[async_trait]
pub trait SpecializedNode: Send + Sync {
    /// Node's DID (canonical did:octo:z<base58btc>).
    fn node_did(&self) -> &WireDid;
    /// Payload kinds this node serves.
    fn served_payload_kinds(&self) -> &[PayloadKindId];
    /// Build a RouterAnnouncePayload for mesh gossip.
    fn announce(&self) -> RouterAnnouncePayload;
    /// Handle an incoming payload.
    async fn handle_payload(
        &self,
        envelope: &NodeEnvelope,
        payload: &[u8],
    ) -> Result<NodeEnvelope, ProtocolError>;
}
```

#### Wallet Node Lifecycle

```rust
pub struct WalletNode {
    pub identity: Arc<IdentityKey>,
    pub signer: Arc<HsmAdapter>,
    pub transport: Arc<NodeTransport>,
    /// Mesh network this node belongs to. Never all-zero.
    pub network_id: NetworkId,
    /// Shared secret for the mesh HMAC key.
    pub network_secret: [u8; 32],
}

impl WalletNode {
    /// Register as a receiver on the transport; broadcast the announce so
    /// mesh peers cache the `(node_id, served_payload_kinds)` pair per
    /// RFC-0870 §QuotaRouterNode `broadcast_announce` + RFC-0871 §Test
    /// Vectors TV5.
    pub async fn start(&self) -> Result<(), ProtocolError> {
        self.transport.register_receiver(Arc::new(self.clone()));
        self.broadcast_announce().await?;
        Ok(())
    }

    /// Build + sign + broadcast the announce for this wallet node.
    ///
    /// The announce body is the Layer 1 `RouterAnnouncePayload`, borsh-encoded
    /// per §Algorithms — not bincode, and not a per-node JSON variant. It
    /// travels under the wallet namespace's own announce payload kind, in a
    /// signed `NodeEnvelope` with a content-derived nonce and a real TTL.
    pub async fn broadcast_announce(&self) -> Result<usize, TransportError> {
        let network_key = self.network_key();
        let announce = NodeAnnounceBuilder::new(self.node_id(), self.network_id)
            .served_payload_kinds(self.served_payload_kinds().to_vec())
            .build(&network_key);
        let bytes = build_announce_envelope(
            &self.signature_form_did(),
            WALLET_ANNOUNCE,
            &announce,
            ANNOUNCE_TTL_SECS,
            |preimage| self.identity.sign(preimage),
        )?;
        let ctx = SendContext::default();
        Ok(self.transport.broadcast(&bytes, &ctx).await)
    }

    /// Mesh-channel HMAC key derived from the mesh shared secret, bound to
    /// the network id: `HKDF-Expand(ikm = shared_secret, info = network_id,
    /// L = 32)`. The keying material is a SECRET shared by the mesh, not
    /// public data: a key derived from the network id alone would let
    /// anyone who knew the network id forge an announce.
    fn network_key(&self) -> [u8; 32] {
        derive_network_key(&self.network_secret, &self.network_id).expect("hkdf")
    }
}

#[async_trait]
impl NetworkReceiver for WalletNode {
    async fn on_receive(
        &self,
        payload: &[u8],
        context: &ReceiveContext,
    ) -> Result<(), TransportError> {
        let envelope: NodeEnvelope = borsh::from_slice(payload)?;
        // Validate DID, nonce, TTL
        // Verify authorization (signature over envelope_id, from_did, payload)
        // Dispatch to payload_kind handler
        match envelope.payload_kind {
            WALLET_SIGN_ED25519 => self.handle_sign(envelope).await,
            WALLET_MINT_CAPABILITY => self.handle_mint(envelope).await,
            WALLET_ATTENUATE_CAPABILITY => self.handle_attenuate(envelope).await,
            WALLET_RESOLVE_DID => self.handle_resolve(envelope).await,
            _ => Err(ProtocolError::UnknownPayloadKind),
        }
    }
}
```

### Determinism Requirements

**Class A (protocol-level):** Envelope serialization is canonical via borsh. `envelope_id` is BLAKE3-256 of canonical_ser. Both must be byte-exact across independent implementations.

**Class B (off-chain):** Mesh routing, gossip ordering, transport adapter choice. May vary across nodes; consensus only requires eventual delivery.

**Class C (probabilistic):** `nonce` uniqueness assumes sender behaves correctly; replay defense requires per-(sender, node_type) cache.

### RFC-0008 Execution Class Mapping

| Component                 | Class | Reason                                       |
| ------------------------- | ----- | -------------------------------------------- |
| Envelope serialization    | A     | Canonical borsh, BLAKE3 hash                 |
| `envelope_id` computation | A     | BLAKE3 deterministic                         |
| DID parsing               | A     | RFC-0010 canonical                           |
| Signature verification    | A     | ed25519-dalek deterministic                  |
| Capability verification   | A     | RFC-0957 attenuation invariant deterministic |
| Mesh routing              | B     | Adapter-dependent                            |
| Replay defense            | C     | Sender behavior                              |

### Error Handling

```rust
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("invalid DID shape: {0}")]
    InvalidDid(#[from] DidError),
    #[error("unknown payload kind: {0:?}")]
    UnknownPayloadKind(PayloadKindId),
    #[error("replay detected: envelope_id={0:?}")]
    ReplayDetected([u8; 32]),
    #[error("nonce reuse: sender={0:?}, nonce={1:?}")]
    NonceReuse(WireDid, [u8; 32]),
    #[error("expired: expired_at_unix_ms={1}, now={0}")]
    Expired(u64, u64),
    #[error("authorization failed: {0}")]
    AuthorizationFailed(String),
    #[error("unknown authorization discriminator: {0:?}")]
    UnknownAuthDiscriminator([u8; 16]),
}
```

## Performance Targets

| Operation                               | Target                            | Measurement                     |
| --------------------------------------- | --------------------------------- | ------------------------------- |
| Envelope serialize (borsh)              | < 100 µs for typical 1KB envelope | Bench `serialize_envelope`      |
| DID parse                               | < 10 µs                           | Bench `wire_to_raw`             |
| Signature verify (Ed25519)              | < 50 µs                           | Bench `ed25519_dalek::verify`   |
| Envelope hash (BLAKE3-256 of 1KB)       | < 5 µs                            | Bench `blake3::hash`            |
| Capability verify (RFC-0957)            | < 1 ms (per RFC-0957 G1)          | Bench `verify_capability_token` |
| End-to-end wallet sign request via mesh | < 100 ms (1-hop local)            | Integration test                |

## Implicit Assumptions Audit

| Assumption                                                            | Where Relied Upon                                                | Blast Radius if False                                    | Mitigation / Status                                       |
| --------------------------------------------------------------------- | ---------------------------------------------------------------- | -------------------------------------------------------- | --------------------------------------------------------- |
| `octo-ident` is Layer 1 (decades-stable)                              | All `from_did` fields validated via `octo_ident::CanonicalCodec` | If octo-ident changes shape, all envelopes break         | RFC-0010 locks the codec; Layer 1 freeze                  |
| `octo-transport::NodeTransport` continues to provide fan-out + fan-in | Envelope routing                                                 | If transport semantics change, envelope reception breaks | octo-transport is Layer 1; RFC-0870 already depends on it |
| Ed25519 remains the canonical signing curve                           | All signature auth                                               | Curve migration is breaking                              | RFC-0853 §F1 lists PQC migration as future work           |
| RFC-0957 attenuation invariant holds                                  | `Authorization::Capability` verification                         | If invariant breaks, capabilities can be weakened        | RFC-0957 §Attenuation Invariant is type-level enforced    |
| Wallet has access to a clock for TTL checks                           | `expires_at_unix_ms` enforcement                                 | If clock skew, false accept/reject                       | RFC-0970 §Replay Protection handles skew tolerance        |
| Mesh routing is best-effort                                           | `RecipientRef::Broadcast`                                        | If mesh partition, envelopes may not arrive              | Existing gossip retry (RFC-0862)                          |

### Categories to Audit (per BLUEPRINT §Implicit Assumptions Audit)

- **Schema stability** — envelope wire format must be canonical across implementations.
- **Upgrade safety** — new payload_kind = additive (RFC-allocated UUID + Raw escape hatch).
- **Rollback safety** — old nodes fail-closed on unknown kinds (RFC-0965 §3.2 pattern).
- **Mixed-version** — old nodes reject new envelope variants; new nodes reject old auth discriminators they don't know.
- **External dependency** — depends on `octo-ident` + `octo-transport` + `ed25519-dalek` + `blake3`.

## Security Considerations

| Concern                    | Mitigation                                                                       |
| -------------------------- | -------------------------------------------------------------------------------- |
| Replay attack              | `envelope_id` uniqueness + `nonce` per-(sender, node_type) cache + TTL           |
| Signature forgery          | Ed25519 verification per signature; RFC-0970 §Crypto substrate                   |
| Capability weakening       | RFC-0957 §Attenuation Invariant attenuation invariant type-level enforced        |
| Cross-domain trust         | Each node type declares own trust root via `RouterAnnouncePayload`               |
| TTL skew                   | Tolerance window per RFC-0970 §Replay Protection                                 |
| DID spoofing               | `octo_ident::CanonicalCodec::parse()` validates canonical wire form              |
| Unknown payload kind       | RFC-0965 §3.2 fail-closed pattern (reject unknown kinds, don't silently drop)    |
| Unknown auth discriminator | `Authorization::Raw` allows forward-compat; fail-closed if no handler registered |

## Adversary Analysis

**A1 — Replay attack on signed envelope:**

- Threat actor: passive network observer or compromised node forwarding
- What they gain: re-trigger paid payload (e.g., wallet-sign request), double-spend authorization
- Adversary action: capture `NodeEnvelope` with valid signature + non-expired TTL; replay it to the same node
- Defense: `envelope_id` uniqueness cache + `nonce` per-sender cache + TTL

**A2 — Capability forgery:**

- Threat actor: holder of compromised low-tier key attempting unauthorized capability issuance
- What they gain: ability to mint capabilities without being the registered issuer
- Adversary action: mint `CapabilityToken` without being the issuer
- Defense: RFC-0957 §Attenuation Invariant invariant + Ed25519 sig on token mint

**A3 — Cross-domain trust escalation:**

- Threat actor: compromised identity node operator or misconfigured mesh peer
- What they gain: cross-domain trust (identity-tier payload executed on quota-tier trust root)
- Adversary action: send envelope from identity node to quota node with reputation-tier payload
- Defense: `RouterAnnouncePayload` declares trust root per node type

**A4 — TTL manipulation:**

- Threat actor: sender of envelope with rogue TTL
- What they gain: indefinite replay window (bypass short-TTL payment expiry)
- Adversary action: set `expires_at_unix_ms` far in the future
- Defense: per-node-type TTL ceiling (declared in `RouterAnnouncePayload`)

**A5 — Payload kind spoofing (unknown kind handler):**

- Threat actor: attacker probing for unhandled payload kinds to cause silent drop or crash
- What they gain: DoS via unhandled kinds, or silent bypass of payload-kind ACLs
- Adversary action: send envelope with unknown `PayloadKindId`
- Defense: fail-closed rejection; old nodes reject unknown kinds (RFC-0965 §3.2 pattern)

**A6 — Authorization composition attack:**

- Threat actor: holder of one valid mechanism (e.g., signature) attempting to bypass another (e.g., capability caveat)
- What they gain: authorize payload that should require multi-mechanism consensus
- Adversary action: send envelope with `Vec<Authorization>` mixing valid + invalid
- Defense: ALL authorizations must verify (logical AND, not OR)

**A7 — DID spoofing via legacy form:**

- Threat actor: holder of legacy DID form attempting post-deprecation impersonation
- What they gain: pass validation by nodes that haven't applied the deprecation window
- Adversary action: use `did:octo:b<base32>` (legacy) post-deprecation
- Defense: `octo_ident::CanonicalCodec::parse(s, allow_legacy=false)` rejects legacy post-window

## Compatibility

- **Forward:** new payload_kind UUID = additive; old nodes reject unknown kinds (safe).
- **Backward:** old envelope format (none exists yet) → N/A.
- **Cross-version:** mixed-version mesh works as long as both versions know each other's payload kinds (RFC-0965 fail-closed pattern).

## Test Vectors

Test vectors below use a fixed test identity for reproducibility. The seed byte pattern `0x00..0x1f` (32 bytes) yields a deterministic Ed25519 keypair per RFC-0009 §Identity Key Format. All `envelope_id` and signature values are reproducible byte-exact outputs of the algorithms in §Algorithms.

### TV1 — Self-sign envelope with default `InMemorySigner`

**Input:**

- `from_did` = the signature-form DID of the seed key, `did:octo:z<base58btc(public_key)>` (RFC-0872 §Data Structures)
- `to_node_id` = `RecipientRef::Direct([0x01; 32])`
- `payload_kind` = UUID `0x0009:0001:0000:0000:0000:0000:0000:0001` (identity-resolve)
- `payload` = `vec![0x01, 0x02, 0x03]` (3 arbitrary bytes)
- `nonce` = `[0xff; 32]`
- `expires_at_unix_ms` = `1735689600000` (2025-01-01T00:00:00Z) — `Clock` injected as `MockClock { now_unix_ms: 1735689599000 }` so `expires_at = now + 600s`
- `authorization` = `vec![Authorization::Signature { signer_did: <from_did>, sig: <pending> }]`

**Algorithm:**

1. Compute `envelope_unsigned = canonical_ser(NodeEnvelope { envelope_id: [0;32], from_did, to_node_id, payload_kind, payload, authorization: vec![], nonce, expires_at_unix_ms })` (Borsh)
2. `envelope_id = BLAKE3-256(envelope_unsigned)`
3. Compute `preimage = blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE", envelope_id || from_did_wire || payload).as_bytes()` (32 bytes, domain-separated per §Algorithms step 3)
4. `sig_bytes = ed25519-dalek::SigningKey::from_bytes(&seed).sign(preimage)`
5. `signature = Signature::from_bytes(&sig_bytes)`
6. Final envelope = `NodeEnvelope { envelope_id, from_did, ..., authorization: vec![Authorization::Signature { signer_did: from_did.clone(), sig: signature }] }`

**Expected output (deterministic, byte-exact):**

- `envelope_id` — 32-byte BLAKE3-256 of the unsigned serialization above. Exact bytes verified by test fixture `crates/octo-protocol/tests/tv1_self_sign.rs::assert_envelope_id_byte_exact()`.
- `sig` — 64-byte Ed25519 signature of `preimage` (32 bytes). Exact bytes verified by test fixture `crates/octo-protocol/tests/tv1_self_sign.rs::assert_signature_byte_exact()`.

**Receiver validation:** recompute `preimage` per §Algorithms step 3; `verify(sig, preimage, &verifying_key)` returns `Ok(())` per `ed25519-dalek::verify`.

**Cross-implementation parity:** any conformant implementation MUST produce byte-exact identical `envelope_id` and `sig` for the same `(seed, payload, nonce, expires_at_unix_ms)`. Parity test: `crates/octo-protocol/tests/tv1_cross_impl_parity.rs`.

### TV2 — Receiver rejects expired envelope

**Input:** Same as TV1, but `expires_at_unix_ms = 1_000_000` (1970-01-01 + ~16 minutes) and `MockClock { now_unix_ms: 1_735_689_600_000 }`.

**Expected output:** Receiver returns `Err(ProtocolError::Expired { expired_at_unix_ms: 1_000_000, now: 1_735_689_600_000 })`. The envelope is NOT persisted, NOT processed, and NOT gossiped. Sender sees rejection via returned `NodeEnvelope` response with `ProtocolError::Expired`.

### TV3 — Receiver rejects replayed envelope

**Input:** Take the exact envelope output from TV1 (concrete byte sequence copied from `tv1_self_sign.rs` fixture) and replay it to the same receiver within TTL.

**Expected output:** Receiver returns `Err(ProtocolError::ReplayDetected(envelope_id))` where `envelope_id` matches the TV1 envelope_id byte-exact. The replay cache MUST evict entries at `expires_at_unix_ms + grace_window` (default grace window = 60 seconds; configurable per RFC-0970 §Replay Protection). Test fixture: `crates/octo-protocol/tests/tv3_replay_rejection.rs`.

### TV4 — Receiver accepts envelope with `Vec<Authorization>` containing capability + signature

**Input:** Envelope with `authorization: vec![Authorization::Capability(<concrete RFC-0957 token from fixture `crates/octo-protocol/tests/fixtures/tv4_macaroon.bin`with`PaymentCaveat`and`ValidAfter`caveats>), Authorization::Signature { signer_did: from_did.clone(), sig: <recomputed per §Algorithms step 3 over`envelope_id || from_did_wire || payload`> }]`.

**Expected output:** Receiver validates ALL authorizations (logical AND):

- `Authorization::Capability(token)`: RFC-0957 §Attenuation Invariant attenuation invariant holds + every caveat satisfied (caveat check is local per RFC-0965 §Caveat type enumeration)
- `Authorization::Signature`: ed25519 verification over the §Algorithms step-3 preimage passes
- Both succeed → envelope accepted; payload dispatched to `payload_kind` handler
- Either fails → envelope rejected with `ProtocolError::AuthorizationFailed`

### TV5 — Wallet node announces payload kinds via `RouterAnnouncePayload`

**Input:** `WalletNode::start()` registers the node, then broadcasts the announce. The announce body is the Layer 1 stable `octo_protocol::node::RouterAnnouncePayload`, borsh-encoded, carrying `served_payload_kinds = [WALLET_SIGN_ED25519, WALLET_MINT_CAPABILITY, WALLET_ATTENUATE_CAPABILITY, WALLET_RESOLVE_DID, PAID_QUERY_VERIFY]`, a non-zero `network_id`, a `timestamp_ms` in unix milliseconds, and an HMAC computed with the key derived from the mesh shared secret (`HKDF-Expand(ikm = shared_secret, info = network_id, L = 32)`).

The announce travels in a signed `NodeEnvelope` under the **wallet namespace's own announce payload kind** (`WALLET_ANNOUNCE`), not under a service kind. The envelope carries a content-derived nonce and a real TTL; an announce MUST NOT travel unsigned, with a zero nonce, or with a zero TTL.

**Note on payload-kind announcement:** the served payload kinds are carried by the announce body's `served_payload_kinds` field — the role declaration this RFC's §Node Role specifies. The `RouterAnnouncePayload` extension slot is NOT needed for the wallet: the wallet has no router business data to carry. The dedicated wallet-capability announcement extension remains unnecessary and is not introduced.

**Expected output:** Mesh gossip carries the announce payload to peers; peers cache the announcement by `node_id` **and by the served payload kinds**, for `TTL = 24 hours`. A cached announce whose `timestamp_ms` is more than 24 hours old is dropped rather than kept. Subsequent `NodeEnvelope` to `WALLET_SIGN_ED25519` can be addressed via `RecipientRef::Domain(canonical_did)` for fan-out to any node advertising the wallet capability, where `canonical_did` is the wallet's RFC-0010 canonical DID, derived from the announced `node_id` (RFC-0872 §Algorithms (A2 and A4)). The `Domain` slot carries the canonical form; the envelope's `from_did` and `signer_did` carry the signature form.

### TV6 — Test-only `MockLedgerSigner` signs capability mint request

**Input:** Same as TV1 but with `signer = Arc::new(MockLedgerSigner::new(seed, public_key))` (TEST-ONLY adapter; see test fixture `crates/octo-wallet/src/hsm/tests/mock_ledger_signer.rs`). The production `LedgerSigner` accepts a device handle, NOT a host seed — see RFC-0009 HsmAdapter mandate and `crates/octo-wallet/src/hsm.rs::LedgerSigner::connect`.

**Expected output:** Identical envelope bytes to TV1 (deterministic Ed25519 is signer-agnostic). The DIFFERENCE from TV1 in PRODUCTION: the Ledger device prompts the user on-device to confirm signing; if the user rejects, `HsmError::UserRejected` propagates as `WalletError::Hsm(HsmError::UserRejected)`.

**Cross-implementation parity:** `InMemorySigner` and `MockLedgerSigner` produce byte-exact identical signatures for the same `(seed, msg)` — verified by test `crates/octo-wallet/src/hsm/tests/both_signers_produce_same_signature_for_same_input`.

### TV7 — Cross-domain envelope (identity resolve from quota node context)

**Input:** Quota node receives a forward request; to authorize the asker, it dispatches `WALLET_RESOLVE_DID` envelope to the wallet node over NodeTransport. The envelope carries the asker's claimed DID as `payload`.

**Expected output:** Wallet node resolves DID via `HolderRegistry::lookup_by_did(payload)` (defined in `crates/octo-wallet/src/holder_registry.rs` per RFC-0957-A1) and returns a response `NodeEnvelope` with `payload = borsh::serialize(DidResolutionResult { did: WireDid, holder_pub: Ed25519PublicKey, audience_did: WireDid })` where `DidResolutionResult` is defined in `crates/octo-protocol/src/resolution.rs` (referenced by RFC-0957-A1 §HolderRegistry.lookup_by_did). Quota node uses the result to validate the original request.

### TV8 — Borsh serialization byte-exact across two independent implementations

**Test setup:** Two conformant implementations (Rust reference + hypothetical Rust or Python port) MUST produce byte-exact identical borsh bytes for the same `NodeEnvelope` input.

**Expected output:** Both implementations, given the same `NodeEnvelope` value, produce a borsh byte string `s` such that `s == borsh::serialize(envelope)` (Rust) AND `s == external_impl_serialize(envelope)` (port). The `envelope_id = BLAKE3-256(s)` is identical across implementations.

The full byte-exact parity is verified by two complementary mechanisms:

1. Hand-computed reference envelopes in `crates/octo-protocol/tests/tv8_reference_envelopes.rs` (3 known-good envelopes with full byte dumps).
2. Cross-implementation property test with 10,000 random envelopes: `crates/octo-protocol/tests/tv8_property_test.rs`.

## Alternatives Considered

1. **Central `NodeType` enum** — REJECTED. Upgrade-hostile. Adds churn on every new node.
2. **Central `PayloadKind` enum (Rust)** — REJECTED. Same constraint.
3. **Central `Authorization` enum without Raw** — REJECTED. Same constraint; can't add new auth types.
4. **String-based protocol IDs (libp2p / DIDComm)** — REJECTED. UUIDs are more rigorous; W3C registration overhead not needed at MVP.
5. **XCM-style typed instruction enum (Polkadot)** — REJECTED. Upgrade-hostile.
6. **4-byte method selector (Ethereum ABI)** — REJECTED. Too small (256 kinds exhausting).
7. **Method selector from signature hash (Ethereum)** — REJECTED. Same constraint.
8. **gRPC + protobuf service definitions** — REJECTED for primary, accepted as inspiration. UUIDs replace string method names.

## Implementation Phases

### Phase 1 — Core envelope (Layer 1 stable)

- `crates/octo-protocol/` new crate
- `NodeEnvelope`, `PayloadKindId`, `Authorization`, `RecipientRef`, `ProtocolError`
- borsh serde impls + BLAKE3 envelope_id computation
- DID validation via `octo_ident::CanonicalCodec::parse()`
- Implementation mission: TBD — file under `missions/claimed/0870-b-envelope-adoption.md` consumes this phase.

### Phase 2 — Wallet node (Layer 2 specialized)

- `crates/octo-wallet-node/` new crate (or fold into `octo-wallet`)
- `WalletNode` struct + `NetworkReceiver` impl
- `IdentityKey::sign` routes through `HsmAdapter` (close the gap)
- Wallet payload kinds: `WALLET_SIGN_ED25519`, `WALLET_MINT_CAPABILITY`, `WALLET_ATTENUATE_CAPABILITY`, `WALLET_RESOLVE_DID`
- Implementation mission: `missions/claimed/0009-a-hsm-routing.md` (HSM closure prerequisite); new mission file under `missions/claimed/0870-b-envelope-adoption.md`
- Identity resolver node (NEW) — mission TBD at promotion
- Reputation anchor node (RFC-0968 wiring) — mission TBD at promotion
- Capability issuer node (RFC-0957-A1 extension) — mission TBD at promotion

### Phase 4 — Per-extension crate extraction

- `crates/octo-cap-macaroon/` from `crates/octo-wallet/src/capability/macaroon.rs` — mission `missions/claimed/0957-ext-macaroon-crate.md`
- `crates/octo-cap-zk/` from `crates/octo-wallet/src/capability/zk_mint.rs` — mission `missions/claimed/0957-ext-zk-crate.md`
- `crates/octo-cap-federation/` from `crates/octo-wallet/src/capability/federation.rs` — mission TBD at promotion
- Each crate registers `CapabilitySpec` via plugin

### Phase 5 — Paid query (caveat composition)

- New caveat type `PaymentCaveat` (RFC-0965 reserved range 0x1A-0xCF)
- `RouterAnnouncePayload` declares pricing policy per payload_kind
- Wallet authorization = `Authorization::Capability(token)` with `PaymentCaveat`
- Implementation mission: TBD — file under `missions/open/` with slug TBD at promotion-to-Accepted time.

## Key Files to Modify

- **NEW** `crates/octo-protocol/` — envelope types + dispatch
- **AMEND** `crates/octo-wallet/Cargo.toml` — add `octo-protocol` dep
- **AMEND** `crates/octo-wallet/src/identity.rs` — `IdentityKey::sign` routes through `HsmAdapter`
- **AMEND** `crates/octo-wallet/src/identity.rs` — `AudienceId::from_str` validates via `CanonicalCodec`
- **AMEND** `crates/octo-wallet/src/capability/macaroon.rs` — extract to `octo-cap-macaroon` crate (Phase 4)
- **AMEND** `crates/quota-router-core/src/node/mod.rs` — quota node uses envelope
- **AMEND** `crates/quota-router-core/src/proxy.rs::handle_request` — gateway authenticator via envelope

## Future Work

| Item                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | Owner      | Schedule                           | RFC/mission pointer                                   |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- | ---------------------------------- | ----------------------------------------------------- |
| ZK-authorized requests (RFC-0958 + envelope `Authorization::Proof`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | TBD        | post-v2.0                          | RFC-0958 + RFC-0957-ext-zk mission                    |
| Threshold-MPC for high-value transitions (BLS via `Authorization::ThresholdSignature`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | TBD        | post-v2.0                          | RFC-0971 destination-node role consolidation          |
| Cross-chain anchoring (specialized node ↔ external chain)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | TBD        | post-v2.0                          | RFC-0968 reputation extension                         |
| DID method registration with W3C (RFC-0009 §IA-4)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | @mmacedoeu | post-v1.0                          | RFC-0009 IA-4                                         |
| PQC identity substrate (RFC-0853 §F1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | TBD        | post-v2.0 (PQC migration timeline) | RFC-0853 §F1                                          |
| Capability delegation chains (wallet → issuer → downstream capability holder)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | TBD        | post-v2.0                          | RFC-0957 §Attenuation Invariant attenuation extension |
| Paid query subscription model (pre-paid capacity, drain over time)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | TBD        | post-v2.0                          | Phase 5 mission (file at promotion)                   |
| Cross-domain DID resolution (resolver chains across specialized nodes)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | TBD        | post-v2.0                          | RFC-0009 §Future Work                                 |
| Mesh routing QoS (per-payload-kind priority in `SendContext`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | TBD        | post-v2.0                          | RFC-0870 transport extension                          |
| ~~Wallet-capability announcement extension RFC~~ — **closed by the announce wire-contract amendment**: the announce body now carries `served_payload_kinds` directly, so no separate extension RFC is needed. The extension slot remains available for node-role-specific data that is not a role declaration (RFC-0870 §Phase 2 Mesh Expansion).                                                                                                                                                                                                                                                                      | @mmacedoeu | closed 2026-11-14                  | RFC-0871 §Test Vectors TV5                            |
| ~~Identity-form semantics: which DID form `from_did`, `signer_did` and `RecipientRef::Domain` carry, the join between the node id and the two DID forms (total in one direction, invertible for the signature form, non-invertible for the canonical form), and the response-envelope construction rules~~ — **closed by RFC-0872** (Accepted 2026-11-14): the three identity representations are named, the field→form assignment is fixed, and the response-envelope construction rules are specified. The implementation mission is `missions/open/0872a-specialized-node-identity-forms-and-response-envelope.md`. | @mmacedoeu | closed 2026-11-14                  | RFC-0872                                              |

> **Note on Future Work table:** per `docs/05-process/engineering-rules.md` §Deferred versus unspecified rule, Future Work items MUST carry an owner + schedule. Items marked `TBD` will be assigned owners at promotion-to-Accepted time; the table is included now to prevent the "specified-but-unspecified" trap.

## Rationale

### Why no central enums

CipherOcto's RFC-0965 already established the precedent: caveat types use a 1-byte discriminator with reserved ranges for future extensions. This RFC generalizes that pattern to 16 bytes (`PayloadKindId`) for payload kinds and `Authorization::Raw` discriminator for authorization mechanisms. **New types = new RFC, not new code change in core crates.**

### Why per-extension crates

Per-RFC-0965 + RFC-0957 + RFC-0967, the capability substrate is wide-cross-cutting with infinite business scenarios. Stuffing all capability types into `crates/octo-wallet/src/capability/macaroon.rs` (1905 lines) is unsustainable. Per-extension crates (Layer 4) keep core stable.

### Why wallet as specialized node

Hardware wallets exist. They have keys, screens, buttons, transports. Treating them as "substrate called by another process" is dishonest about their nature. They ARE network nodes; the host is just one peer. The protocol envelope lets a hardware wallet on a phone (BLE) or desktop (USB HID) join the mesh directly.

### Why no wallet-to-storage dependency

`PreSharedKeyVerifier { storage: Arc<dyn KeyStorage> }` (proposed earlier) is weak design: any business rule added to verification (master key bypass, rate limit pre-check, team-based permissions) would need replication. The wallet is a pure crypto primitive; business rules live in the node-side handler. Wallet asks via envelope; node answers.

### Why `Vec<Authorization>`

Single-mechanism authorization (signature OR capability OR proof) doesn't compose. Real workflows need: "wallet presents capability token (proves authority to call this payload kind) + signature (proves freshness)". `Vec<Authorization>` with logical-AND semantics is the cleanest composition.

## Version History

| Version | Date       | Author                   | Note                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------- | ---------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| v0.1    | 2026-08-08 | @cipherocto + @mmacedoeu | Initial planned RFC. Concept + scope + design goals + dependency graph + Alternatives Considered. Full §Specification, §Data Structures, §Algorithms, §Test Vectors, §Adversary Analysis to be expanded when moved to `rfcs/draft/`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| v0.2    | 2026-08-08 | @cipherocto + @mmacedoeu | **Promoted Planned → Draft.** File moved via `git mv` from `rfcs/planned/networking/0871-specialized-node-protocol-envelope.md` to `rfcs/draft/networking/0871-specialized-node-protocol-envelope.md` (commit `b355cb5b`). Full Draft content added in this follow-up: §Specification (system architecture + data structures with full Rust struct definitions + algorithms with send/receive flows + lifecycle requirements with `SpecializedNode` trait + `WalletNode` impl + determinism requirements + execution class mapping + error handling); §Adversary Analysis (A1-A7 with **threat actor / what they gain / adversary action / defense** structure per round-1 finding); §Test Vectors (TV1-TV8 with deterministic byte-exact reproduction algorithms + domain-separated signing preimage `blake3::derive_key("OCTO_NODEENVELOPE_V1_SIGNATURE", envelope_id                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |     | from_did_wire |     | payload)`+ cross-implementation parity assertions +`Clock`injection requirement). Skeleton`(sketch)`markers removed. Line refs in prose replaced with §section or symbol references per`no-line-refs-anywhere`. RFC-0008 added to §Dependencies with Planned-status assumption note. Ready for multi-round adversarial review per BLUEPRINT §RFC Process. Cross-references amendment commit `a539330d`(RFC v1.1-v2.0 amendments: 0957, 0965, 0969, 0870, 0009, 0010) + mission commit`99de280e` (6 refactor missions: 0009-a, 0010-d, 0870-b, 0957-ext-macaroon, 0957-ext-zk, 0969-a). Round-1 adversarial review fixes folded into this version. |
| 1.0     | 2026-08-09 | @cipherocto + @mmacedoeu | **Accepted.** Promoted from Draft after 7-round adversarial review per BLUEPRINT §RFC Process. R1: removed `(sketch)` markers + §Test Vectors skeleton → full byte-exact reproduction algorithms + added `Clock` injection requirement; R2: §Adversary Analysis A1–A7 restructured per 5-Question Test template (threat actor / what they gain / adversary action / defense); R3: §Implicit Assumptions Audit added (IA-1 wall-clock skew, IA-2 nonce uniqueness, IA-3 HSM trust, IA-4 payload-kind discrimination); R4: §Lifecycle Requirements added for `SpecializedNode` state machine (Designated / Active / Suspect / Handover / Demoted); R5: §RFC-0008 Execution Class Mapping table added (signature/HMAC = Class A, capability verification = Class A, broadcast_announce = Class A, HSM routing = Class A, Clock = Class A); R6: `WalletNode::broadcast_announce` rewritten to faithfully mirror RFC-0870 §QuotaRouterNode `broadcast_announce` pattern (uses `self.announce_payload` field + `network_key()` HKDF-Expand placeholder, no phantom methods); R7 = DRY for session artifacts. Cross-RFC Consistency Checklist verified: shared types (DID codec RFC-0010, BLAKE3 RFC-0853, macaroon RFC-0957, capability caveat RFC-0965), DAG dependencies (no cycles, RFC-0008 Planned status noted), dual-stake model (no tokenomics touched), execution class mapping (table present). 6 implementation missions filed per §Implementation Phases (Phase 1–5 coverage). File moved via `git mv` from `rfcs/draft/networking/` to `rfcs/accepted/networking/`; cross-references in `rfcs/accepted/process/0010-canonical-did-codec.md` + `docs/research/2026-08-08-specialized-node-protocol-research.md` updated to new path; `rfcs/README.md` index updated. |
| 1.1     | 2026-10-07 | @mmacedoeu               | **Node role defined here; sole reference.** Added §Node Role — Payload-Kind Declared. This section is now the sole normative definition of node role in the RFC set. Role is the set of `PayloadKindId` UUIDs a node serves (`SpecializedNode::served_payload_kinds()`), announced in `RouterAnnouncePayload`; there is no closed taxonomy. Removes the contradiction with RFC-0871's own G1: this RFC previously forbade a central `NodeType` enum in §Alternatives Considered while RFC-0009 still defined one. Authority derives from the payload kinds a node serves rather than being asserted by a role name, so a third-party node acquires it by serving the in-boundary inference attestation kind, with no discriminator allocated and no core edit. `NodeType` is retained only as a computed projection for CLI, storage records, and operator tooling; it is explicitly not a wire discriminator and not an authorization input. Fail-closed on unknown payload kinds is preserved (§Adversary Analysis A5). RFC-0009 amended in place the same day (v1.2).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| 1.2     | 2026-11-14 | @mmacedoeu               | **Announce wire contract + node-role discovery aligned with the substrate.** §Lifecycle Requirements (Wallet Node Lifecycle sketch) now shows the announce as the Layer 1 `octo_protocol::node::RouterAnnouncePayload` (borsh, RFC-0870 §Phase 2 Mesh Expansion amendment), built through `NodeAnnounceBuilder` and carried in a signed `NodeEnvelope` under the wallet namespace's own announce payload kind (`WALLET_ANNOUNCE`) with a content-derived nonce and a real TTL — the previous sketch broadcast the payload body directly, unsigned, and left the network-key derivation as an `unimplemented!()` placeholder. The network key is now `HKDF-Expand(ikm = shared_secret, info = network_id, L = 32)`: the keying material is a secret shared by the mesh, not the node's signing key and not public network data, because the announce is the message peers trust to describe their members. §Node Role — Payload-Kind Declared (Discovery) now records that the announce carries the served payload kinds directly in `served_payload_kinds` and that peers cache the announcement against those kinds; §Test Vectors TV5 rewritten to match (24-hour cache TTL, unix-millisecond timestamp, no separate wallet-capability extension). §Node Role remains the sole normative definition of node role; no central role enum is introduced.                                                                                                                                                                                                                                                                                                                                                                                                                    |
| 1.3     | 2026-11-14 | @mmacedoeu               | **Identity-form and response-envelope gaps named and delegated.** §Node Role (Discovery) now states that an announce travels under its node namespace's own announce payload kind and that the carrying envelope is signed with a content-derived nonce and a real TTL, and §Test Vectors TV5 is rewritten to match (24-hour cache TTL, unix-millisecond timestamp, no separate wallet-capability announcement extension). The identity-form question — which DID form `from_did`, `signer_did` and `RecipientRef::Domain` carry, given that `verify_authorization_signature` recovers the verifying key from the DID payload and the RFC-0010 canonical DID's payload is a hash — is _not_ settled here: it is delegated to RFC-0872, together with the response-envelope construction rules that `SpecializedNode::handle_payload` needs and that no node type currently implements. §Future Work closes the wallet-capability announcement extension row (the extension slot remains available for non-role data) and opens the identity-form row.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 1.4     | 2026-11-14 | @mmacedoeu               | **Identity-form contradiction corrected at its three sites, pending RFC-0872 acceptance.** The round-1 adversarial review of RFC-0872 found that RFC-0871 still asserted the opposite form in three places, so the contradiction RFC-0872 exists to fix was still live in the document that states it. §Data Structures — `from_did`'s doc comment now names the signature-form DID (`did:octo:z<base58btc(public_key)>`), states that the RFC-0010 canonical DID is a hash of the key and does not verify, and records that `CanonicalCodec::parse` accepts both forms and cannot distinguish them. §Algorithms — the envelope-send step no longer says `from_did = wallet.canonical_did()`; it names the signature-form DID and says where the canonical DID does travel (`RecipientRef::Domain`). §Design Goals — the G4 row no longer claims "all identities use canonical DID"; it now says each identity-bearing field carries exactly one specified form, per RFC-0872, and the metric is unchanged. §Future Work — the identity-form row's pointer drops the RFC status pin (RFC number only, per the repo's referencing convention) and its schedule reads "open — pending RFC-0872 acceptance".                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| 1.5     | 2026-11-14 | @mmacedoeu               | **The `nonce` field's two derivations recorded.** The round-2 adversarial review of RFC-0872 found that RFC-0872 defines a content-derived nonce for the response path while RFC-0871 documents only the per-sender counter — two derivations of one field, with the substrate describing one of them, which is the class of gap RFC-0872 exists to close. §Data Structures — the `nonce` doc comment now names both: a _request_ uses the per-sender counter, a _response_ uses RFC-0872's content-derived derivation. §Algorithms — the envelope-send step now says which derivation it uses and points at the other. No wire change: both derivations produce a 32-byte nonce unique per sender.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 1.6     | 2026-11-14 | @mmacedoeu               | **The `Domain` slot's form stated in §Test Vectors TV5.** The round-6 adversarial review of RFC-0872 found that TV5 still wrote `RecipientRef::Domain(wallet_did)` without saying which form `wallet_did` is — the one slot whose form RFC-0872 assigns to the canonical DID, and the one a peer cannot fill in without being told. TV5 now names the canonical DID and says how a peer that learned only the announce obtains it: derive it from the announced `node_id` (RFC-0872 §Algorithms (A2 and A4)). The identity-form row of §Future Work also stops describing the join as one-way — RFC-0872 defines it in both directions, invertible for the signature form.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| 1.7     | 2026-11-14 | @mmacedoeu               | **The identity-form Future Work row closed.** RFC-0872 was Accepted on 2026-11-14 after a 7-round adversarial review (R7 = DRY), which settled the question this row tracked: which DID form `from_did`, `signer_did` and `RecipientRef::Domain` carry, the join between the node id and the two DID forms, and the response-envelope construction rules. The row is struck through with a pointer to RFC-0872 and to its implementation mission, `missions/open/0872a-specialized-node-identity-forms-and-response-envelope.md`, which moved out of `missions/deferred/` when the RFC was Accepted.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| 1.8     | 2026-12-15 | @mmacedoeu               | **RFC-0137's amendment set is applied.** §Test Vectors TV1's `from_did` names the signature-form DID the envelope's own rule assigns (`did:octo:z<base58btc(public_key)>`, RFC-0872 §Data Structures) instead of writing out the malformed literal the RFC-0009 example carried. In-place amendment.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Related RFCs

- RFC-0009, RFC-0010 — Identity substrate, DID codec
- RFC-0126 — Canonical serialization
- RFC-0853 — BLAKE3 + channel binding
- RFC-0862 — Atomic transaction + gossip
- RFC-0870 — Distributed quota router network (reference specialized node)
- RFC-0903 — Virtual API key system
- RFC-0957, RFC-0957-A1 — Capability token format + HolderRegistry
- RFC-0958 — ZK capability subclass
- RFC-0959, RFC-0959-A1 — Ask settlement + market delivery
- RFC-0964 — Constraint encoding
- RFC-0965 — Capability extension format (caveat discriminator pattern)
- RFC-0968 — Reputation persistence
- RFC-0969 — Dual pipeline authorization
- RFC-0970 — Forwarding-hop auth (TTL millisecond)
- RFC-0971 — Destination-node role consolidation

## Notes

- Section retired on Draft promotion (2026-08-08). The Planned-era placeholder note "expand §Specification... when moved to draft" is now obsolete — all sections are populated. Round-1 adversarial review notes are filed under `docs/reviews/rfc-0871/` (not committed per `docs-reviews-temporary`).
- Implementation will land as multi-mission decomposition per RFC-0870 SpecializedNode pattern. Implementation phases listed in §Implementation Phases above with mission pointers per phase.
