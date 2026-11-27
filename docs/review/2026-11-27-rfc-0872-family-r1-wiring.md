# Adversarial review — lens: THE NODE WIRING AND THE RECIPIENT (family R1)

Repository: `/home/mmacedoeu/_w/ai/cipherocto` (branch `next`). Read-only review; no repository file was
modified. The RFC text is the oracle.

Oracles read:

- `rfcs/accepted/networking/0875-the-node-envelope-path-runs-the-dispatcher-check-set.md`
- `rfcs/accepted/networking/0876-a-request-names-its-recipient-by-its-canonical-did.md`
- `rfcs/accepted/networking/0872-specialized-node-identity-and-response-envelope.md`
- `rfcs/accepted/networking/0873-did-string-forms-and-migration.md` (cross-referenced for the canonical form)

---

## 1. Findings

| id   | severity | file:line                                                                                                                                                                                                                                                                                          | RFC section                                                                    | one-line statement                                                                                                                                                                                                                                       |
| ---- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| W-01 | HIGH     | `crates/octo-identity-resolver-node/src/backend.rs:255` (+ `crates/quota-router-core/src/node/mod.rs:522,541`, `octo-transport/src/node_transport.rs:180`)                                                                                                                                         | RFC-0876 Rule G5.19; §Implementation Phases Phase 2 bullets 1–2                | The sender's half of G5.19 is unimplemented: the only production sender of a `Named` envelope hands it to a recipient-blind transport, and the canonical-DID→node-id join has **no production caller** (tests only).                                     |
| W-02 | MEDIUM   | `crates/octo-capability-issuer-node/src/node.rs:151-154`, `crates/octo-identity-resolver-node/src/node.rs:220-223`, `crates/octo-reputation-anchor-node/src/node.rs:137-140`                                                                                                                       | RFC-0875 Rule G5.12 (both paragraphs); §Implementation Phases Phase 2 bullet 2 | Three nodes install a dispatcher whose `node_id` is `None` when their (optional) identity is absent, and the misconfiguration is never reported at construction — a literal violation of two `MUST`s in Rule G5.12.                                      |
| W-03 | MEDIUM   | `crates/octo-protocol/src/dispatch.rs:154` (`permissive`), `:705` (`test_dispatcher`), `crates/octo-wallet-node/src/node.rs:126`, `crates/octo-capability-issuer-node/src/node.rs:171`, `crates/octo-identity-resolver-node/src/node.rs:240`, `crates/octo-reputation-anchor-node/src/node.rs:157` | RFC-0875 §Implementation Phases Phase 1 bullet 4                               | The "test-only" helpers were never made test-only and never deprecated: `permissive()` and `test_dispatcher()` are `pub` in production builds, and each node crate re-exports a `pub fn default_dispatcher()` built from `permissive()`.                 |
| W-04 | MEDIUM   | `crates/octo-wallet-node/src/lib.rs:30-33`                                                                                                                                                                                                                                                         | RFC-0875 Rule G5.10 (and RFC-0871 §Adversary Analysis A6 as cited)             | The crate doc claims "Each handler verifies `Vec<Authorization>` … (logical AND, no shortcut)". No handler ever sees the envelope's authorization vector; only `envelope.payload` is decoded. The claim is false of the code.                            |
| W-05 | LOW      | `crates/octo-wallet-node/src/node.rs:10`                                                                                                                                                                                                                                                           | — (RFC-0871 §Wallet Node Lifecycle)                                            | "advertises four payload kinds" is stale: `WALLET_PAYLOAD_KINDS` has five.                                                                                                                                                                               |
| W-06 | LOW      | `crates/octo-wallet-node/src/node.rs:11-12`                                                                                                                                                                                                                                                        | RFC-0875 Rule G5.9                                                             | The module doc describes the inbound path as "`EnvelopeDispatcher` (replay defense + signature verification)"; the path is `ReferenceDispatcher::admit`, a ten-check set, and `EnvelopeDispatcher` is a different trait. Understates what the node runs. |

---

## 2. Findings in full

### W-01 — HIGH — the sender's obligation (G5.19) has no implementation

**Code — the only production sender of a `Named` envelope**
`crates/octo-identity-resolver-node/src/backend.rs:253-262`

```rust
let mut envelope = NodeEnvelope::build(
    from_did.clone(),
    RecipientRef::Named(octo_ident::WireDid::new(hop_did.to_owned())),
    octo_protocol::payload_kind::IDENTITY_RESOLVE,
    payload.clone(),
    vec![],
    chain_ctx.envelope_id, // nonce: reuse envelope_id for replay-defense alignment
    expires_at_unix_ms,
    VERSION_TAG_V2,
)
```

and it is then handed to the transport's `request_response` (`backend.rs:288-299` region), which in
`octo-transport/src/node_transport.rs:180` walks **every healthy sender in turn** — the transport has
no per-peer addressing method at all (`node_transport.rs` exposes only `broadcast:48`,
`send_via_transport_type:85`, `send_best:132`, `request_response:180`).

**Code — the resolution helper exists but has no production caller**
`crates/quota-router-core/src/node/mod.rs:522,541`

```rust
    pub fn resolve_named_recipient(
    ...
    pub fn resolve_recipient(
```

Grep over the whole tree: the only callers are the unit tests at
`crates/quota-router-core/src/node/mod.rs:1202, 1206, 1231, 1240`. Likewise
`build_node_envelope_to` / `wrap_outbound_envelope_to`
(`crates/quota-router-core/src/node/envelope_v2.rs:123, 147, 334`) are called only from
`node/mod.rs:1255` (a test).

**RFC**
`rfcs/accepted/networking/0876-...-canonical-did.md:543-546`

> **Rule G5.19 (sender-side resolution).** A sender that addresses an envelope to
> `RecipientRef::Named(did)` MUST deliver that envelope to the node whose canonical DID is
> `did`, and to no other node. If the sender cannot resolve `did` to a node it knows, it MUST
> NOT deliver the envelope.

`rfcs/accepted/networking/0876-...-canonical-did.md:1079-1088` (§Implementation Phases, Phase 2)

> - `crates/quota-router-core/src/node/mod.rs`: the peer cache's canonical-DID join
>   (`node_id_for_domain`) exists and is correct; give it a **production caller** in the
>   forwarding path, so that a `Named` recipient resolves to a node id and a `Named` recipient
>   that resolves to no cached peer is **not** forwarded. …
> - The mesh delivery path that carries a `NodeEnvelope` to a resolved peer: it must be able to
>   address **one** peer rather than every healthy transport (`octo-transport`'s
>   `NodeTransport::request_response` currently walks every sender in order). This is the
>   substrate the sender's obligation needs, and it does not exist today.

**Why they disagree.** The resolver's hop request names the hop by canonical DID, but nothing
resolves that name to a node id and nothing routes to one peer: the envelope is pushed at every
healthy transport in turn. Two `MUST`s of G5.19 are therefore unmet — "deliver … to the node whose
canonical DID is `did`, and to no other node" and "if it cannot resolve `did` … it MUST NOT deliver
the envelope" (the resolver backend holds no peer cache at all, so it cannot resolve it). The
Phase 2 obligations (production caller + one-peer addressing substrate) are unimplemented.

**Mitigation (does not clear the finding).** The receiver half is fail-closed
(`crates/octo-protocol/src/dispatch.rs:603-654`), so a hop request delivered to the wrong node is
refused there — no cross-node content leak. What is broken is the sender's rule and the
liveness it was written for: a named hop request can only be answered if it happens to reach the
right node.

**Smallest correct fix.** (a) Give `PeerCache`'s canonical-DID join a production caller in the
forwarding path: resolve `RecipientRef::Named(did)` → node id via `resolve_named_recipient`, and
**refuse to forward** when it resolves to nothing. (b) Add a one-peer delivery method to
`NodeTransport` (address a single `NetworkSender` bound to the resolved node) and use it for the
resolver's hop request instead of `request_response`.

---

### W-02 — MEDIUM — Rule G5.12: a dispatcher with `node_id: None` is installed, and the misconfiguration is not reported at construction

**Code**
`crates/octo-capability-issuer-node/src/node.rs:145-161`

```rust
fn dispatcher_for(config: &CapabilityIssuerNodeConfig) -> ReferenceDispatcher {
    let dispatcher_config = octo_protocol::dispatch::DispatcherConfig {
        max_ttl_secs: MAX_TTL_SECS,
        served_kinds: octo_protocol::payload_kind::served_kinds_with_responses(
            crate::CAPABILITY_PAYLOAD_KINDS,
        ),
        node_id: config
            .identity
            .as_ref()
            .and_then(|i| i.public_key_bytes_array()),
    };
```

(same shape at `crates/octo-identity-resolver-node/src/node.rs:214-230` and
`crates/octo-reputation-anchor-node/src/node.rs:131-147`; the wallet's is
`crates/octo-wallet-node/src/node.rs:148-155`, where `identity` is required but a non-32-byte key
still yields `None`).

The deviation is documented in the code itself —
`crates/octo-capability-issuer-node/src/node.rs:84-90`:

> **A node with no identity has no node id**, and a receiver with no node id refuses **every**
> inbound envelope with `ProtocolError::InvalidRecipient` (RFC-0875 Rule G5.12). The
> misconfiguration is reported here rather than at construction: `CapabilityIssuerNode::new`
> keeps its infallible signature, …

**RFC**
`rfcs/accepted/networking/0875-...-dispatcher-check-set.md:486-496`

> **Rule G5.12 (fail closed on a missing node id).** A receiver that has no node id MUST refuse
> every inbound envelope with `ProtocolError::InvalidRecipient`, and MUST report the
> misconfiguration at construction.
>
> **The receiver path's dispatcher MUST be configured from the node's own configuration.** A node
> MUST install on its registered receiver path a dispatcher that carries (i) **that node's own
> node id**, … A node MUST NOT install a dispatcher whose `node_id` is `None` …

`rfcs/accepted/networking/0875-...:1159-1160` (§Implementation Phases, Phase 2)

> - The nodes' constructors require an identity for the receiver role, and report the
>   misconfiguration at construction when one is absent (Rule G5.12).

**Why they disagree.** Two `MUST`s are unmet: the constructor does not report the missing
identity (the node's `new` stays infallible and the misconfiguration surfaces only as a runtime
refusal), and a receiver path with no identity installs a dispatcher whose `node_id` is `None`,
which the second paragraph forbids outright. The _first_ clause of Rule G5.12 (refuse every
inbound envelope) is honoured — `crates/octo-protocol/src/dispatch.rs:564-569` refuses — so this is
a specified-behaviour defect, not an admission hole.

**Smallest correct fix.** Make the receiver role require an identity: either make `identity`
non-optional in the three configs, or make `new` fallible and return a configuration error when
the identity is absent (or when the key is not 32 bytes); and make `dispatcher_for` unreachable
with `node_id: None` (assert/`expect` at construction rather than a runtime `Option`).

---

### W-03 — MEDIUM — the "test-only" dispatcher helpers are neither test-only nor deprecated

**Code**
`crates/octo-protocol/src/dispatch.rs:144-160`

```rust
impl DispatcherConfig {
    /// Permissive config: 1-hour TTL ceiling, all payload kinds served, and
    /// **no node id**.
    …
    /// … this constructor is a **test-only** helper …
    #[must_use]
    pub fn permissive() -> Self {
```

`crates/octo-protocol/src/dispatch.rs:705-720`

```rust
pub fn test_dispatcher(now_unix_ms: u64) -> ReferenceDispatcher {
    test_dispatcher_for([0x01; 32], now_unix_ms)
}
…
/// Public so integration tests in `tests/` can use it.
pub fn test_dispatcher_for(node_id: [u8; 32], now_unix_ms: u64) -> ReferenceDispatcher {
```

Neither carries `#[deprecated]`, `#[cfg(test)]` or `#[doc(hidden)]`; both are `pub` items of a
production build. `test_dispatcher()` is built on `permissive()` with node id `[0x01; 32]` and an
**empty** served-kind list — i.e. permissive on payload kind — so a production wiring that reached
it would admit any payload kind addressed to that node id. In addition, each node crate re-exports
a permissive dispatcher in production: `crates/octo-wallet-node/src/node.rs:126`,
`crates/octo-capability-issuer-node/src/node.rs:171`,
`crates/octo-identity-resolver-node/src/node.rs:240`,
`crates/octo-reputation-anchor-node/src/node.rs:157` (all `pub fn default_dispatcher()`).

**RFC**
`rfcs/accepted/networking/0875-...:1147-1150` (§Implementation Phases, Phase 1)

> - `DispatcherConfig::permissive()` and `test_dispatcher()` become **test-only** helpers and are
>   marked as such (deprecation), with the tree's own call sites migrated in the same change.

**Why they disagree.** The requirement is a two-part obligation (test-only **and** marked as such
by deprecation). Neither is discharged: the helpers remain reachable from production code and
carry no deprecation attribute, and the four node crates wrap `permissive()` in a `pub` function
that a production caller can install.

**Smallest correct fix.** Add `#[deprecated(note = "test-only helper; install DispatcherConfig::… with the node's own node id and served kinds")]`
to `DispatcherConfig::permissive`, `test_dispatcher` and `test_dispatcher_for`, and either mark the
four node crates' `default_dispatcher()` `#[cfg(test)]` or deprecate it the same way.

---

### W-04 — MEDIUM — the wallet crate doc claims a handler-side authorization check that does not exist

**Code**
`crates/octo-wallet-node/src/lib.rs:30-33`

> //! Each handler verifies `Vec<Authorization>` per RFC-0871 §Adversary
> //! Analysis A6 (logical AND, no shortcut). HSM-routed signing goes
> //! through `Arc<dyn HsmAdapter>` …

**What the code does.** `crates/octo-wallet-node/src/node.rs:256-292` decodes **only**
`envelope.payload` into a request struct and calls the handler; the envelope's `authorization`
vector is never read after `admit` returned. The handler signatures
(`crates/octo-wallet-node/src/handlers/*.rs`, e.g. `resolve.rs:83`, `attenuate.rs:121`) take a
request struct with no authorization field. The substrate itself states the limit —
`crates/octo-protocol/src/dispatch.rs:27-35`:

> Check 10 verifies every `Authorization::Signature` in the envelope and **nothing else**. A
> `Capability`, a `Proof` or a `ThresholdSignature` authorization is **not** verified by this
> check set … the consuming handler must verify that authorization itself (RFC-0957 / RFC-0958).

**RFC**
RFC-0875 Rule G5.10 is the substrate rule quoted above; the doc cites RFC-0871 §Adversary
Analysis A6 for the logical-AND behaviour that the code does not implement at the handler.

**Why they disagree.** The doc asserts a per-handler authorization verification (logical AND) that
the code never performs — and, structurally, cannot perform, because the handler is not given the
authorization vector. A capability-only envelope is therefore admitted and answered.

**Smallest correct fix.** Correct the doc to state that the check set verifies signatures only and
that capability/proof authorizations are **not** verified on this path (or, if the intent is that
the handlers verify them, thread `envelope.authorization` into the handlers and verify there).

---

### W-05 — LOW — stale payload-kind count in the wallet node's module doc

`crates/octo-wallet-node/src/node.rs:10-14`

> //! `WalletNode` advertises four payload kinds from the RFC-0871
> //! `WALLET_*` namespace. Each request envelope is dispatched via
> //! `EnvelopeDispatcher` (replay defense + signature verification) then
> //! routed to the appropriate handler (`sign`, `mint`, `attenuate`,
> //! `resolve`).

`crates/octo-wallet-node/src/lib.rs:91-97` lists **five** kinds
(`WALLET_SIGN_ED25519`, `WALLET_MINT_CAPABILITY`, `WALLET_ATTENUATE_CAPABILITY`,
`WALLET_RESOLVE_DID`, `PAID_QUERY_VERIFY`), and `node.rs:242-249` itself describes the fifth arm.
The doc omits it. Fix: say five and name the paid-query arm.

---

### W-06 — LOW — the wallet node's module doc misnames and understates its inbound path

`crates/octo-wallet-node/src/node.rs:11-12` says the inbound path is "dispatched via
`EnvelopeDispatcher` (replay defense + signature verification)". The path is
`ReferenceDispatcher::admit` (`crates/octo-wallet-node/src/node.rs:252`), i.e. the ten-check
acceptance check set of RFC-0875 Rule G5.9; `EnvelopeDispatcher` is a different trait
(`crates/octo-protocol/src/dispatch.rs:657`). The crate-level doc
(`crates/octo-wallet-node/src/lib.rs:37-45`) states the ten checks correctly — the node-level doc
is the stale one. Fix: name `ReferenceDispatcher::admit` and the check set.

---

## 3. VERIFIED CLEAN

**1. Every node's inbound path calls `admit`, not `verify_all`.**

- `crates/octo-wallet-node/src/node.rs:250-252` — `handle_envelope` → `self.dispatcher.admit(envelope)?;`
- `crates/octo-capability-issuer-node/src/node.rs:256-258` — same
- `crates/octo-identity-resolver-node/src/node.rs:426-431` — same
- `crates/octo-reputation-anchor-node/src/node.rs:242-244` — same
- No node calls `verify_all`: the only occurrences in the tree are the definition
  `crates/octo-protocol/src/dispatch.rs:351` and its internal use at `dispatch.rs:546`.

**2. The receiver path installs the node's own dispatcher** (node id, non-empty served kinds, TTL ceiling):
`crates/octo-wallet-node/src/node.rs:148-160`, `crates/octo-capability-issuer-node/src/node.rs:145-161`,
`crates/octo-identity-resolver-node/src/node.rs:214-230`, `crates/octo-reputation-anchor-node/src/node.rs:131-147`
(each builds `DispatcherConfig` as a literal with `served_kinds_with_responses(...)` and `max_ttl_secs`).

**3. `Named` is request-only, raw-bytes, retired-spelling-first — in the dispatcher every node delegates to.**
`crates/octo-protocol/src/dispatch.rs:564-589` (Direct/Domain/Broadcast refusals, `InvalidRecipient`)
and `:603-654`:

- retired base32 spelling refused **before any comparison** — `:611-621`;
- retired legacy-hex spellings refused before comparison — `:623-631`;
- request-only gate (`is_response_kind`) — `:633-640`;
- raw-bytes comparison against the receiver's own canonical DID, no canonicalization — `:646-648`.
  `Rule G5.18`'s wording ("MUST accept it when `did` equals its own canonical DID **and** the envelope's
  payload kind is not a response kind, and MUST refuse it otherwise", RFC-0876:70-73) is satisfied.

**4. Each node can state its own canonical DID, derived from its own key (not configured), in the canonical form.**
`crates/octo-wallet-node/src/node.rs:452-457`, `crates/octo-capability-issuer-node/src/node.rs:445-451`,
`crates/octo-identity-resolver-node/src/node.rs:672-678`, `crates/octo-reputation-anchor-node/src/node.rs:425-431`
— all `canonical_did_from_key(&pk)`, i.e. the RFC-0873 canonical form
(`crates/octo-ident/src/did_forms.rs:44-56`), never the signature form
(`did_forms.rs:58-71`). The wallet's inherent `canonical_did()` (`node.rs:365-369`) uses the same
derivation (`CanonicalCodec::mint` + `raw_to_wire` = `canonical_did_from_key`), so it equals the
value the dispatcher compares against (`crates/octo-protocol/src/dispatch.rs:570`).

**5. `RecipientRef` wire encoding is unchanged and `Named` is appended last.**
`crates/octo-protocol/src/recipient.rs:27-67` — no `#[borsh(discriminant = …)]` attribute anywhere on
the enum; declaration order `Direct`(0), `Domain`(1), `Broadcast`(2), `Named`(3) — matching
RFC-0876:1066-1068 ("the variant MUST be appended last and **no** `#[borsh(discriminant = …)]`
attribute may be used on this enum"). The accessors are additive: `is_direct` `:72`,
`is_fanout` `:82` (unchanged, `Named` excluded), `is_named` `:89`, `named_did` `:100`.

**6. Response-envelope construction (RFC-0872).**
`crates/octo-protocol/src/node.rs:558-620` — the response is addressed `RecipientRef::Direct(requester_node_id.0)`
(`:592`), where the requester's node id is recovered from the request's own signature-form `from_did`
(`:572`), the nonce is content-derived (`response_nonce`, `:576`), and a signature authorization is
attached (`:616-619`). Each node serves its request kinds **and** the matching response kinds
(`served_kinds_with_responses`, e.g. `crates/octo-wallet-node/src/node.rs:151-153`), and selects the
response kind from the normative pairing table (`crates/octo-protocol/src/payload_kind.rs:746-767`).
Per-node `handle_payload`: wallet `node.rs:481-513`, capability issuer `node.rs:478-520`,
identity resolver `node.rs:705`, reputation anchor `node.rs:458` — each calls `build_response_envelope`
with the requester-addressed `Direct` slot and a signing closure, so **no response is ever
`Named`-addressed** (RFC-0876: "the `Named` variant is request-only").

**7. The fixture contract is honoured.** RFC-0875:1185-1191 requires `Direct(the node's own node id)`,
a live expiry, and at least one `Authorization::Signature` verifying under the fixture key.
`crates/octo-wallet-node/src/node.rs:735-752` (`envelope_for` + `authorize`),
`crates/octo-reputation-anchor-node/src/node.rs:570-589` (`authorize`), and the issuer/resolver
fixtures (`crates/octo-capability-issuer-node/src/node.rs:712`, `crates/octo-identity-resolver-node/src/node.rs:1183`)
build `Direct(fixture_node_id())`, a live expiry, and a verifying signature.

**8. The resolution helper exists, resolves by node id, and fails closed.**
`crates/quota-router-core/src/node/mod.rs:522-548` — `resolve_named_recipient` joins the peer cache
(keyed by node id) on the derived canonical DID and returns `None` when nothing matches;
`resolve_recipient` maps `RecipientRef::Named` onto it. The "more than one peer" case cannot arise:
the join key is `canonical_did_from_key(node_id)`, a hash of a 32-byte key, so at most one cached
node id can match. (The _caller_ side is the defect — see W-01.)

**9. The resolver's outbound hop request is compliant with RFC-0875 Rule G5.14.**
`crates/octo-identity-resolver-node/src/backend.rs:247-279` — finite expiry (`HOP_REQUEST_TTL_MS = 60_000`,
`:109`), an `Authorization::Signature` under the resolver's own key (`:276-279`), and — after
RFC-0876 — the `Named(hop_did)` recipient (`:255`), which is the form Rule G5.20 admits.

---

## 4. SPEC OBSERVATIONS

1. **RFC-0876 Phase 2 asks for a substrate that the RFC itself says does not exist.** Phase 2 bullet 2
   requires `octo-transport` to be able to "address **one** peer rather than every healthy transport",
   while the same bullet states "This is the substrate the sender's obligation needs, and it does not
   exist today." As written, Phase 2 is not completable without a transport change that is scoped to a
   different crate than the RFC's "Key Files to Modify" table admits (`octo-transport/src/node_transport.rs`
   is listed there, so the scope is intended). The consequence is captured in W-01.
2. **The resolver's own chain test still uses `Broadcast`-addressed response fixtures**
   (`crates/octo-identity-resolver-node/tests/cross_node_chain.rs:602, 668, 720, 814, 859, 903, 956`),
   while the production responder addresses responses `Direct` to the requester's node id
   (`crates/octo-protocol/src/node.rs:592`). RFC-0876 FW-0876-3 records the broadcast form as a
   pre-existing defect it "changes neither", so this is not scored as a finding — but the fixtures no
   longer model the live path.
3. **`RecipientRef` has no `direct_id` accessor.** The lens mentioned one; the tree provides
   `is_direct` / `is_fanout` / `is_named` / `named_did` only
   (`crates/octo-protocol/src/recipient.rs:72-105`). RFC-0876 Phase 1 requires only the additive
   `is_named()` (`:1069`), so the absence is not a rule violation — noted so it is not mistaken for one.
4. **RFC-0876 Phase 2 bullet 4 ("the wallet node's own divergence … moves onto the `Named` variant") is
   vacuous in this tree:** the wallet node builds no outbound request naming a recipient by canonical
   DID (`grep -r "RecipientRef::" crates/octo-wallet-node/src` shows only `Direct` fixtures), so there
   is no divergence to move. Not a finding.

---

## 5. Commands run and results

```
$ cargo test -p octo-protocol -p octo-wallet-node -p octo-capability-issuer-node \
      -p octo-identity-resolver-node -p octo-reputation-anchor-node --lib
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
test result: ok. 47 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 97 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 61 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s
```

(All five crates green; the five lines are octo-protocol, octo-wallet-node, octo-capability-issuer-node,
octo-identity-resolver-node and octo-reputation-anchor-node respectively.)

Read-only greps/reads used (no state-changing git command, no `scripts/validate_cites.sh`, no file
created or modified inside the repository):
`grep` over `crates/`, `octo-transport/src/`, `rfcs/accepted/networking/` for
`admit|verify_all|canonical_did|handle_envelope|handle_payload|RecipientRef::Named|resolve_recipient|
resolve_named_recipient|direct_id|is_direct|named_did|is_named|deprecated|fn test_dispatcher|
default_dispatcher()`; full reads of `crates/octo-protocol/src/{recipient,dispatch,node,payload_kind}.rs`,
`crates/octo-{wallet,capability-issuer,identity-resolver,reputation-anchor}-node/src/node.rs`,
`crates/octo-identity-resolver-node/src/backend.rs`,
`crates/quota-router-core/src/node/{mod.rs,envelope_v2.rs}`, `octo-transport/src/{node_transport,request_response}.rs`,
`crates/octo-wallet-node/src/lib.rs`, `crates/octo-ident/src/{did_forms.rs,lib.rs}`, and the four RFCs.
