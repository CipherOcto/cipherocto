# Adversarial review — the admission path (CipherOcto, branch `next`)

**Scope.** The node-envelope admission path: `crates/octo-protocol/src/dispatch.rs`
(`Dispatcher`, `admit`, `check_recipient`, `verify_all`, `DispatcherConfig`, the validation
cache) and its immediate collaborators (`error.rs`, `envelope.rs`, `authorization.rs`,
`node.rs`, `signing.rs`, `payload_kind.rs`), plus every `DispatcherConfig` construction site in
the four specialized-node crates.

**Oracle.** RFC-0875 (check set, G5.9–G5.17), RFC-0872 (G5.1–G5.7, A1–A6, field→form table,
error table), RFC-0876 (G5.18–G5.20, recipient-step pseudocode), RFC-0871 (envelope, TTL,
adversary analysis), RFC-0873 (F3, F8), RFC-0874 (amended F3, error table).

**Method.** The RFC text is the oracle; the code is the evidence. A test that agrees with the
code is not evidence that the code agrees with the RFC. Everything below was read in the
working tree; no repository file was modified, created or deleted; no state-changing git
command was run; `scripts/validate_cites.sh` was **not** run.

---

## 1. Findings

| id   | severity | file:line                                                                                                                                                                                    | RFC section                                                     | one-line statement                                                                                                                                                                                                                                                 |
| ---- | -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| F-01 | MEDIUM   | `crates/octo-capability-issuer-node/src/node.rs:175` (also `octo-reputation-anchor-node/src/node.rs:161`, `octo-identity-resolver-node/src/node.rs:244`, `octo-wallet-node/src/node.rs:130`) | RFC-0875 §Data Structures; §Implementation Phases, Phase 1      | `default_dispatcher()` is still `pub` and still built from the deprecated `DispatcherConfig::permissive()`, so production wiring can still reach a no-node-id, empty-served-kind dispatcher — the call sites Phase 1 requires migrated in the same change.         |
| F-02 | MEDIUM   | `crates/octo-capability-issuer-node/src/node.rs:86-91` (also `octo-reputation-anchor-node/src/node.rs:72-77`, `octo-identity-resolver-node/src/node.rs:102-107`)                             | RFC-0875 Rule G5.12; §Implementation Phases, Phase 2            | The "MUST report the misconfiguration at construction" half of Rule G5.12 is not implemented: the three nodes keep `identity: Option<…>` and infallible constructors.                                                                                              |
| F-03 | MEDIUM   | `crates/octo-capability-issuer-node/src/node.rs:151-154` (also `octo-reputation-anchor-node/src/node.rs:137`, `octo-identity-resolver-node/src/node.rs:220`)                                 | RFC-0875 Rule G5.12, second paragraph                           | The receiver path installs a dispatcher whose `node_id` is `None` whenever the node has no identity — "A node MUST NOT install a dispatcher whose `node_id` is `None`".                                                                                            |
| F-04 | MEDIUM   | `crates/octo-protocol/src/lib.rs:85-89`, `crates/octo-protocol/src/envelope.rs:81-83`                                                                                                        | RFC-0873 Rule F8; RFC-0874 §Error Handling; RFC-0876 Rule G5.18 | `validate_canonical_did` **accepts** the retired base32 spelling `did:octo:b<52>` that two doc comments say it rejects, so check 2 and `NodeEnvelope::build` admit a retired spelling in `from_did` while the same crate refuses it in the `Named` recipient slot. |
| F-05 | LOW      | `crates/octo-protocol/src/dispatch.rs:41`                                                                                                                                                    | RFC-0875 Rule G5.10                                             | The adversary bullet claims `verify_all` verifies capability authorizations ("HMAC + Ed25519 sig in `verify_all`"); the rule says capability and proof authorizations are **not** verified by the check set.                                                       |
| F-06 | LOW      | `crates/octo-protocol/src/dispatch.rs:45`                                                                                                                                                    | RFC-0875 Rule G5.9 (check 3); RFC-0871 §Adversary Analysis A4   | The bullet says the TTL ceiling comes from `RouterAnnouncePayload`; the ceiling is `DispatcherConfig::max_ttl_secs`, and `RouterAnnouncePayload` has no TTL field at all.                                                                                          |
| F-07 | LOW      | `crates/octo-protocol/src/dispatch.rs:48-49`                                                                                                                                                 | RFC-0875 §Algorithms (check 2)                                  | The bullet claims the `from_did` shape check is a defence against "A7 DID spoofing via legacy form"; RFC-0875 says that claim "is not supported by the code and is not relied on by this document".                                                                |
| F-08 | LOW      | `crates/octo-protocol/src/dispatch.rs:396-399`                                                                                                                                               | RFC-0965 §3.2 pattern; RFC-0875 Rule G5.10                      | The `Authorization::Raw` arm's comment says "production wirings register them at startup"; the substrate has no Raw-handler registration API, so every `Raw` is refused.                                                                                           |
| F-09 | LOW      | `crates/octo-protocol/src/error.rs:35-36`                                                                                                                                                    | RFC-0871 §Adversary Analysis A6                                 | `NonceReuse`'s doc names the cache key `(from_did, node_type)`; the cache keys on `(from_did, nonce)`.                                                                                                                                                             |
| F-10 | LOW      | `crates/octo-protocol/src/error.rs:68-70`, `crates/octo-protocol/src/envelope.rs:146-148`                                                                                                    | RFC-0875 Rule G5.9 (check 3)                                    | Both docs say the TTL ceiling is "declared in `RouterAnnouncePayload`"; that struct carries no TTL field — the ceiling is `DispatcherConfig::max_ttl_secs`.                                                                                                        |
| F-11 | LOW      | `crates/octo-protocol/src/error.rs:13-15`                                                                                                                                                    | RFC-0875 §Algorithms (check 2)                                  | `InvalidDid`'s doc cites RFC-0871 A7 (DID spoofing defense); check 2 is a shape check only and RFC-0875 disclaims reliance on A7.                                                                                                                                  |
| F-12 | LOW      | `crates/octo-protocol/src/envelope.rs:36`                                                                                                                                                    | RFC-0872 §Data Structures, field→form table                     | The struct doc calls `from_did` "sender canonical DID"; the field carries the **signature** form, as the field's own doc says.                                                                                                                                     |
| F-13 | LOW      | `crates/octo-protocol/src/authorization.rs:8-10`                                                                                                                                             | RFC-0871 §Compatibility; RFC-0965 §3.2                          | The module doc presents `Authorization::Raw` as a live escape hatch whose handlers are "registered"; no registry exists in the substrate, so the escape hatch never opens.                                                                                         |

Severity key: **HIGH** = a protocol or security rule is broken; **MEDIUM** = specified behaviour is
wrong or unenforced; **LOW** = documentation / naming / hygiene.

---

## 2. Findings in detail

### F-01 — MEDIUM — the deprecated permissive dispatcher is still publicly reachable from production code

**Code** (`crates/octo-capability-issuer-node/src/node.rs:163-178`):

```rust
/// **Test-only** (RFC-0875 §Implementation Phases, Phase 2): the config it
/// builds is `DispatcherConfig::permissive()` — no node id and an empty
/// served-kind list — and under Rule G5.12 a dispatcher with no node id
/// refuses **every** inbound envelope. …
pub fn default_dispatcher() -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        octo_protocol::dispatch::ValidationCache::new(),
        Box::new(SystemClock),
        octo_protocol::dispatch::DispatcherConfig::permissive(),
    )
}
```

The same function exists in `octo-reputation-anchor-node/src/node.rs:161`,
`octo-identity-resolver-node/src/node.rs:244` and `octo-wallet-node/src/node.rs:130`.
Two crates re-export it publicly:
`crates/octo-capability-issuer-node/src/lib.rs:81-83` and
`crates/octo-reputation-anchor-node/src/lib.rs:47-49`, both with
`#[allow(deprecated)] // … the re-export keeps its path stable.`

The substrate has already done the deprecation half of Phase 1 —
`crates/octo-protocol/src/dispatch.rs:154-161` (`DispatcherConfig::permissive`),
`:710-719` (`test_dispatcher`), `:723-735` (`test_dispatcher_for`) all carry
`#[deprecated(note = "test-only helper (RFC-0875 §Implementation Phases, Phase 1); …")]`.

**RFC-0875, §Data Structures:**

> "Phase 1 therefore marks both helpers **test-only** and deprecates them, and migrates the tree's
> own call sites in the same change, so that no production wiring can reach them by accident
> (§Implementation Phases, Phase 1)."

**RFC-0875, §Implementation Phases, Phase 1:**

> "- `DispatcherConfig::permissive()` and `test_dispatcher()` become **test-only** helpers and are
> marked as such (deprecation), with the tree's own call sites migrated in the same change."

**Why they disagree.** The deprecation landed; the migration of the tree's own call sites did
not. Four `pub fn default_dispatcher()` bodies in the node crates still call the deprecated
constructor, and two of them are re-exported from the crate root with the deprecation warning
suppressed — so the deprecation signal is exactly cancelled at the points where a production
consumer would reach it. A caller that installs `default_dispatcher()` on a receiver path gets a
dispatcher with `node_id: None` and an **empty** served-kind list; under Rule G5.12 the first
refuses every inbound envelope, and the second makes check 5 vacuous
(`crates/octo-protocol/src/dispatch.rs:183`: `self.served_kinds.is_empty() || …`).

The rule's normative form is RFC-0875 Rule G5.12, second paragraph:

> "A node MUST NOT install a dispatcher whose `node_id` is `None`, and MUST NOT install a
> dispatcher whose served-kind list is empty, because an empty served-kind list is **permissive**
> in the substrate (`DispatcherConfig::serves` returns `true` for every kind when the list is
> empty) and the served-kind check would then be vacuous on the live inbound path."

That obligation is satisfied on the _live_ receiver paths (see VERIFIED CLEAN), but the
permissive dispatcher remains **reachable**, which is precisely what Phase 1's "so that no
production wiring can reach them by accident" forbids.

**Secondary effect, observed.** The unmigrated call sites are the only deprecated uses left in
the tree, and they make the repository's own lint rule fail: `cargo clippy --all-targets
--all-features -- -D warnings` (CLAUDE.md, "Lint (must pass with zero warnings)") reports four
`use of deprecated associated function … DispatcherConfig::permissive` warnings — one per node
crate.

**Smallest correct fix.** Make `default_dispatcher()` non-public in the four node crates
(`fn`, not `pub fn`), or move it behind `#[cfg(test)]` / a `testing` feature, and drop the two
`pub use` re-exports at `octo-capability-issuer-node/src/lib.rs:83` and
`octo-reputation-anchor-node/src/lib.rs:49`. That closes the accidental-reach path without
touching any wire behaviour. If the re-exports must stay for path stability, mark them
`#[deprecated]` rather than `#[allow(deprecated)]`, so the deprecation is visible to consumers.

---

### F-02 — MEDIUM — the construction-time misconfiguration report of Rule G5.12 is not implemented

**Code** (`crates/octo-capability-issuer-node/src/node.rs:82-91`):

```rust
    /// **A node with no identity has no node id**, and a receiver with no
    /// node id refuses **every** inbound envelope with
    /// `ProtocolError::InvalidRecipient` (RFC-0875 Rule G5.12). The
    /// misconfiguration is reported here rather than at construction:
    /// `CapabilityIssuerNode::new` keeps its infallible signature, and the
    /// refusal itself names the missing node id. A node that only serves
    /// outbound traffic may legitimately run without one.
    pub identity: Option<Arc<octo_wallet::identity::IdentityKey>>,
```

and `crates/octo-capability-issuer-node/src/node.rs:191-199`:

```rust
impl CapabilityIssuerNode {
    /// Construct a new `CapabilityIssuerNode`.
    #[must_use]
    pub fn new(config: CapabilityIssuerNodeConfig) -> Self {
        let dispatcher = dispatcher_for(&config);
```

The same shape is in `crates/octo-reputation-anchor-node/src/node.rs:72-77` + `:179` and
`crates/octo-identity-resolver-node/src/node.rs:102-107` + `:298`. The wallet node is the
counter-example: its identity is a required field
(`crates/octo-wallet-node/src/node.rs:55`, `pub identity: Arc<IdentityKey>`), so it cannot be
misconstructed at all.

**RFC-0875, Rule G5.12:**

> "**Rule G5.12 (fail closed on a missing node id).** A receiver that has no node id MUST refuse
> every inbound envelope with `ProtocolError::InvalidRecipient`, and MUST report the
> misconfiguration at construction."

**RFC-0875, §Implementation Phases, Phase 2:**

> "- The nodes' constructors require an identity for the receiver role, and report the
> misconfiguration at construction when one is absent (Rule G5.12)."

**Why they disagree.** The first clause (refuse every inbound envelope) is implemented — see
VERIFIED CLEAN. The second clause (report at construction) is not: `CapabilityIssuerNode::new`,
`ReputationAnchorNode::new` and `IdentityResolverNode::new` are infallible and return `Self`,
so a caller cannot learn at construction that the node has no node id. The code's own doc
comment states the deviation outright ("The misconfiguration is reported here rather than at
construction"), and the only report that exists is the per-envelope refusal at dispatch time
(`crates/octo-protocol/src/dispatch.rs:567-571`) — that is a _dispatch-time_ diagnostic, not a
_construction-time_ one. RFC-0875's own risk table treats the two as different:
"a node configured without an identity is refused by Rule G5.12 (fail closed), so the blast
radius is availability, not confidentiality — mitigated: … the construction-time misconfiguration
is reported".

**Smallest correct fix.** Make the three constructors fallible and report at construction:
change `pub fn new(config) -> Self` to `pub fn new(config) -> Result<Self, NodeError>` and
return a new error variant (e.g. `NodeError::MissingIdentity`) when
`config.identity` is `None`. If the outbound-only node must remain constructible, add an
explicit `new_outbound_only` constructor and require the receiver-role constructor to take a
non-`Option` identity — the RFC's Phase-2 wording ("the nodes' constructors require an
identity for the receiver role") supports exactly this split.

---

### F-03 — MEDIUM — the receiver path can install a dispatcher with `node_id: None`

**Code** (`crates/octo-capability-issuer-node/src/node.rs:145-162`):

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

and `crates/octo-reputation-anchor-node/src/node.rs:137`,
`crates/octo-identity-resolver-node/src/node.rs:220` are the same shape. The wallet node's
equivalent (`crates/octo-wallet-node/src/node.rs:158`) is
`node_id: config.identity.public_key_bytes_array()` — infallible, because the wallet's identity
is required.

**RFC-0875, Rule G5.12, second paragraph:**

> "**The receiver path's dispatcher MUST be configured from the node's own configuration.** A node
> MUST install on its registered receiver path a dispatcher that carries (i) **that node's own
> node id**, … A node MUST NOT install a dispatcher whose `node_id` is `None`, and MUST NOT
> install a dispatcher whose served-kind list is empty …"

**Why they disagree.** `dispatcher_for` is the builder used on the registered receiver path
(`crates/octo-capability-issuer-node/src/node.rs:405-419` — `self_clone_to_receiver` installs
`dispatcher_for(&node.config)`; likewise `octo-reputation-anchor-node/src/node.rs:386-400`,
`octo-identity-resolver-node/src/node.rs:629-643`, `octo-wallet-node/src/node.rs:417-432`). When
the node has no identity, that path installs a dispatcher with `node_id: None`, which the rule
forbids outright. The consequence is fail-closed (every inbound envelope is refused with
`InvalidRecipient`), so the blast radius is availability — but the rule is stated as a MUST NOT
about what the node _installs_, and the code installs the forbidden dispatcher.

Note the asymmetry: the served-kind list is non-empty on every node's receiver path, so the
second half of the same paragraph holds; only the `node_id` half is violated, and only on the
three nodes whose identity is optional.

**Smallest correct fix.** In the three `dispatcher_for` builders, resolve the node id once and
refuse to build a receiver-path dispatcher without it — e.g. return
`Result<ReferenceDispatcher, NodeError>` and propagate `MissingIdentity` from
`self_clone_to_receiver`/`new`. This is the same construction-time report F-02 asks for; the
two fixes can land together.

---

### F-04 — MEDIUM — the retired base32 spelling is accepted in `from_did`, against two doc comments that say it is rejected

**Code** (`crates/octo-protocol/src/lib.rs:83-89`):

```rust
/// Validate that a wire-form DID string matches the canonical shape.
///
/// Per RFC-0871 §Specification, every `from_did` field MUST be validated via
/// `octo_ident::CanonicalCodec::parse()`. Legacy `did:octo:b<base32>` form is
/// rejected post-deprecation window (RFC-0010 §`parse` step 3).
pub fn validate_canonical_did(input: &str) -> Result<WireDid, ProtocolError> {
    CanonicalCodec::parse(input, false).map_err(ProtocolError::from)
}
```

`crates/octo-protocol/src/envelope.rs:80-83` repeats the claim:

```rust
    /// Validates `from_did` shape via `octo_ident::CanonicalCodec::parse()` —
    /// legacy `did:octo:b<base32>` is rejected post-deprecation window.
```

But `crates/octo-ident/src/lib.rs:401-419` — the callee — accepts it:

```rust
    fn parse(input: &str, allow_legacy_bare: bool) -> Result<WireDid, DidError> {
        if let Some(rest) = input.strip_prefix("did:octo:z") { … }
        if let Some(rest) = input.strip_prefix("did:octo:b") {
            if rest.len() != 52 { … }
            let legacy = LegacyWire(format!("did:octo:b{rest}"));
            return Self::legacy_to_wire(&legacy);
        }
```

`legacy_to_wire` (`crates/octo-ident/src/lib.rs:363-393`) decodes the 52 base32 characters and
returns the **canonical** wire form — so a retired spelling is _accepted and rewritten_, not
rejected.

**RFC-0873, Rule F8:**

> "- **Rule F8 — parsers own one form.** A parser MUST NOT accept a shape it
> does not own **except where the shape is indistinguishable from a shape it
> does own at the byte level**; in that case the parser MUST accept it …"

The retired base32 spelling (`did:octo:b` + 52 chars) is _distinguishable_ from the
`did:octo:z` shape by its prefix, so the exception does not apply to it.

**RFC-0876, Rule G5.18 (the retired-spelling obligation the tree already honours elsewhere):**

> "A receiver MUST refuse a retired spelling **before** any comparison, with a diagnostic that
> names the retired form — `DidError::LegacyFormExpired` for the retired base32 spelling, and the
> artifact owner's own diagnostic for the legacy hex forms."

**RFC-0874, §Error Handling table** (the amended vocabulary's row for the retired spelling):

> "| The retired base32 spelling (`did:octo:b` + 52 base32 chars, terminal char `a` or `q`) | `DidError::LegacyFormExpired` | **existing variant** … In the amended vocabulary this is the **only** input that yields it …"

**Why they disagree.** The tree's own vocabulary refuses the retired spelling where it is read
as an identity — `crates/octo-ident/src/did_forms.rs:176-190` (`parse_identity_did` →
`LegacyFormExpired`), which is exactly what the `Named` recipient slot uses
(`crates/octo-protocol/src/dispatch.rs:611-621`). The _same crate_, one boundary over, accepts
the retired spelling in `from_did`: check 2 (`crates/octo-protocol/src/dispatch.rs:448`) and
`NodeEnvelope::build` (`crates/octo-protocol/src/envelope.rs:114`) both route through
`validate_canonical_did`, which rewrites the retired spelling into the canonical form and lets
the envelope proceed. The two doc comments (`octo-protocol/src/lib.rs:85-86`,
`octo-protocol/src/envelope.rs:82`) state the opposite of what the code does.

Consequence: a sender that puts the retired base32 spelling in `from_did` produces an envelope
that is admitted, and the receiver's response is addressed to the requester through
`node_id_from_signature_did` (`crates/octo-protocol/src/node.rs:499-520`) — which base58-decodes
the field. The retired spelling does not decode as base58, so the requester's node id is not
recoverable from it, and RFC-0875 Rule G5.13 ("A sender MUST set `from_did` to the **signature
form** of its own key") is violated with no receiver-side diagnostic.

**Smallest correct fix.** Make the envelope boundary use the identity-aware reader that the
`Named` slot already uses, so the retired spelling is refused by name before anything else:
in `validate_canonical_did`, reject `did:octo:b` explicitly (returning
`DidError::LegacyFormExpired`, which maps to `ProtocolError::InvalidDid` through the existing
`From<DidError>` at `crates/octo-protocol/src/error.rs:96-100`), and correct the two doc
comments to say what the code then does. Note the fix must be applied at the _envelope_ boundary
too (`NodeEnvelope::build` calls the same helper, so one change covers both).

---

### F-05 — LOW — the A2 bullet claims capability authorizations are verified

**Code** (`crates/octo-protocol/src/dispatch.rs:41`):

```rust
//! - A2 capability forgery → HMAC + Ed25519 sig in `verify_all`.
```

**RFC-0875, Rule G5.10:**

> "**Rule G5.10 (authorization verification is signature-only, and the authorization vector MUST
> NOT be empty).** Check 10 verifies every `Authorization::Signature` in the envelope, and
> nothing else. A `Capability` or a `Proof` authorization MUST NOT be treated as verified by this
> document's check set, and a receiver MUST NOT apply an envelope's effect on the strength of a
> `Capability` or a `Proof` authorization alone: the consuming handler MUST verify that
> authorization under RFC-0957 or RFC-0958 before the envelope's effect is applied."

**Why they disagree.** `verify_all` does exactly what Rule G5.10 says — the `Capability` arm is
a comment and a fall-through (`crates/octo-protocol/src/dispatch.rs:370-374`: "Layer 1
placeholder: accept presence, defer to extension on dispatch") — so the _code_ is conformant.
The bullet is not: it tells a reader that a capability forgery is stopped by `verify_all`, which
is false, and it contradicts the module's own section header twelve lines above
("What check 10 does — and what it does not", `crates/octo-protocol/src/dispatch.rs:28-36`:
"A `Capability`, a `Proof` or a `ThresholdSignature` authorization is **not** verified by this
check set").

**Smallest correct fix.** Rewrite the bullet to match Rule G5.10, e.g.
"- A2 capability forgery → **not** stopped by `verify_all`; a capability/proof authorization is
accepted on presence and the consuming handler must verify it (RFC-0957 / RFC-0958,
RFC-0875 Rule G5.10)."

---

### F-06 — LOW — the A4 bullet names the wrong source of the TTL ceiling

**Code** (`crates/octo-protocol/src/dispatch.rs:45`):

```rust
//! - A4 TTL manipulation → ceiling clamp via `RouterAnnouncePayload`.
```

**Why they disagree.** The ceiling is `DispatcherConfig::max_ttl_secs`
(`crates/octo-protocol/src/dispatch.rs:116`, applied at `:451-461` in `admit`:
`envelope.exceeds_ttl_ceiling(now_unix_ms, self.config.max_ttl_secs)`). `RouterAnnouncePayload`
(`crates/octo-protocol/src/node.rs:162-177`) carries `version`, `node_id`, `network_id`,
`served_payload_kinds`, `timestamp_ms`, `hmac`, `extensions` — **no TTL field at all**, so
nothing can clamp against it. The receiver path installs its own ceiling
(`crates/octo-wallet-node/src/node.rs:116` `MAX_TTL_SECS`, and the equivalents in the other
three nodes).

**Smallest correct fix.** Change the bullet to "- A4 TTL manipulation → ceiling clamp at
`DispatcherConfig::max_ttl_secs` (the node's configured ceiling, RFC-0875 Rule G5.12)."

---

### F-07 — LOW — the A7 bullet claims a defence RFC-0875 explicitly disclaims

**Code** (`crates/octo-protocol/src/dispatch.rs:48-49`):

```rust
//! - A7 DID spoofing via legacy form → canonical DID validation at construct
//!   + `EnvelopeDispatcher::dispatch` re-validation.
```

**RFC-0875, §Algorithms:**

> "Check 2 is `validate_canonical_did`, which is a **shape** check: `did:octo:z` followed by 43–44
> base58 characters. The canonical form and the signature form are syntactically identical
> (RFC-0872 Rule G1.2), so **check 2 cannot detect a form mismatch**, and it does not claim to. The
> substrate's own module comment claiming that this step is a defence against "A7 DID spoofing via
> legacy form" is not supported by the code and is not relied on by this document."

**Why they disagree.** The RFC names _this very comment_ as the claim it rejects. The bullet
asserts a legacy-form defence that the check does not provide (and, per F-04, that the
underlying validator does not provide either, since it accepts the retired base32 spelling).

**Smallest correct fix.** Delete the bullet, or restate it as "- A7 DID spoofing via legacy form
→ **out of scope for the check set**: check 2 is a shape check only (RFC-0875 §Algorithms); the
form rules live in RFC-0873 Rule F8 and at the boundary that owns the field."

---

### F-08 — LOW — the `Raw` arm claims a registration API that does not exist

**Code** (`crates/octo-protocol/src/dispatch.rs:391-400`):

```rust
                Authorization::Raw {
                    discriminator,
                    body: _,
                } => {
                    // Forward-compat: fail-closed if no handler is
                    // registered (RFC-0965 §3.2 pattern). The dispatcher
                    // ships with no Raw handlers by default; production
                    // wirings register them at startup.
                    return Err(ProtocolError::UnknownAuthDiscriminator(*discriminator));
                }
```

**Why they disagree.** The _behaviour_ is right (fail closed, which RFC-0875 Rule G5.10 leaves
to the owning specifications). The _comment_ is not: `crates/octo-protocol/src/` contains no
registry or registration entry point for `Authorization::Raw` — a search of the crate for
`register`/`registry` returns only unrelated hits (`payload_kind.rs` prose, `hop_signature.rs`
comments). The only construction site for `Authorization::Raw` in the tree is
`crates/octo-protocol/src/authorization.rs:284` (a test). So no production wiring _can_
register a Raw handler; every `Raw` envelope is refused with
`ProtocolError::UnknownAuthDiscriminator`.

**Smallest correct fix.** Either add the registration API the comment promises (a
`HashMap<[u8;16], Arc<dyn RawAuthorizationHandler>>` on the dispatcher, consulted before the
refusal), or correct the comment to state the current truth: "no Raw handler can be registered
today, so every `Raw` authorization is refused."

---

### F-09 — LOW — `NonceReuse`'s doc names the wrong cache key

**Code** (`crates/octo-protocol/src/error.rs:34-36`):

```rust
    /// Nonce reuse within TTL: `nonce` was already observed for
    /// `(from_did, node_type)` within the TTL window.
```

**Why they disagree.** The cache keys on `(from_did_wire, nonce)`
(`crates/octo-protocol/src/dispatch.rs:196-204`:
`seen_nonces: HashMap<(String, [u8; 32]), u64>`), and check 9 looks the pair up with exactly
those two components (`crates/octo-protocol/src/dispatch.rs:494-498`:
`cache.has_nonce(envelope.from_did.as_str(), &envelope.nonce)`). There is no node type in the
key, and RFC-0875 Rule G5.9's check 9 is stated as "the `(from_did, nonce)` pair has not been
seen". A reader who trusts the error doc would look for a per-node-type nonce space that does
not exist.

**Smallest correct fix.** Change the doc to "(from_did, nonce)".

---

### F-10 — LOW — the TTL-ceiling docs name a struct that carries no ceiling

**Code** (`crates/octo-protocol/src/error.rs:68-70`):

```rust
    /// TTL exceeded the per-node-type ceiling declared in `RouterAnnouncePayload`.
    /// Per RFC-0871 §Adversary Analysis A4 (TTL manipulation defense).
```

and `crates/octo-protocol/src/envelope.rs:145-148`:

```rust
    /// True if `now_unix_ms + max_ttl_secs * 1000 > expires_at_unix_ms`
    /// (TTL exceeds the per-node-type ceiling from `RouterAnnouncePayload`).
```

**Why they disagree.** `RouterAnnouncePayload` (`crates/octo-protocol/src/node.rs:162-177`) has
no TTL field; the ceiling is `DispatcherConfig::max_ttl_secs`
(`crates/octo-protocol/src/dispatch.rs:116`). The ceiling is per _node_, configured by the
operator, not "per-node-type declared in an announce".

**Smallest correct fix.** Replace "the per-node-type ceiling declared in `RouterAnnouncePayload`"
with "the node's configured TTL ceiling (`DispatcherConfig::max_ttl_secs`)" in both places.

---

### F-11 — LOW — `InvalidDid` cites an adversary analysis the RFC disclaims

**Code** (`crates/octo-protocol/src/error.rs:13-15`):

```rust
    /// `from_did` did not validate via `octo_ident::CanonicalCodec::parse()`.
    /// Per RFC-0871 §Adversary Analysis A7 (DID spoofing defense).
```

**Why they disagree.** The variant does cover a malformed `from_did` — but RFC-0875 §Algorithms
says check 2 is a shape check that "cannot detect a form mismatch" and that the substrate's
module comment claiming an A7 defence "is not supported by the code and is not relied on by this
document". Citing A7 as the variant's justification repeats the claim RFC-0875 rejects; the
honest citation is RFC-0875 Rule G5.9 (check 2) / RFC-0872 §Error Handling.

**Smallest correct fix.** Replace the A7 citation with "Per RFC-0875 Rule G5.9 (check 2): a
shape check, not a form check."

---

### F-12 — LOW — the envelope struct doc contradicts the field's own form

**Code** (`crates/octo-protocol/src/envelope.rs:36`):

```rust
/// - `from_did` — sender canonical DID (validated via `CanonicalCodec::parse`)
```

**RFC-0872, §Data Structures, field→form table:**

> "| `NodeEnvelope.from_did` | `IdentityForm::SignatureDid` | `base58btc(public_key)` | The signature is verified against the key recovered from this field. |"

**Why they disagree.** The field's own doc comment gets it right
(`crates/octo-protocol/src/envelope.rs:55-70`: "**Form (RFC-0872):** the signature-form DID …
because `verify_authorization_signature` recovers the Ed25519 verifying key from this field's
32-byte payload. The RFC-0010 canonical DID is a hash of the key and does not verify here.").
The struct-level summary contradicts it, and it is the summary a reader sees first. The
signature form is load-bearing: `signature_preimage` binds `from_did`
(`crates/octo-protocol/src/signing.rs:96-102`) and the response path recovers the requester's
node id from it (`crates/octo-protocol/src/node.rs:499-520`).

**Smallest correct fix.** Change the struct doc line to "- `from_did` — sender **signature-form**
DID (RFC-0872 field→form table; validated via `CanonicalCodec::parse`)".

---

### F-13 — LOW — `Authorization::Raw` is documented as a working escape hatch

**Code** (`crates/octo-protocol/src/authorization.rs:7-10`):

```rust
//! `Raw { discriminator, body }` is the escape hatch for unknown future
//! authorization types — old code fails-closed if no handler is registered
//! (RFC-0871 §Compatibility, RFC-0965 §3.2 pattern).
```

**Why they disagree.** The sentence implies a registry of handlers exists somewhere in the
substrate; it does not (see F-08). The consequence is that the escape hatch never opens: every
`Raw` authorization is refused at check 10 with `UnknownAuthDiscriminator`
(`crates/octo-protocol/src/dispatch.rs:399`). The doc is honest about the fail-closed half and
misleading about the "escape hatch" half.

**Smallest correct fix.** Add the closing clause: "— no handler registry exists in this crate
today, so a `Raw` authorization is always refused (RFC-0875 Rule G5.10)."

---

## 3. VERIFIED CLEAN

Each item below was checked against the RFC text and confirmed in the current working tree.

**The ten checks run in the RFC-0875 order, and the first failure wins.**
RFC-0875 §Algorithms, Rule G5.9 gives the order: version → `from_did` shape → TTL ceiling →
expiry → served kind → recipient → response authorization → envelope id → nonce →
authorization vector. `crates/octo-protocol/src/dispatch.rs:437-525` runs exactly that
sequence: `:441` `envelope.verify_version()?` (check 1), `:448`
`crate::validate_canonical_did(...)` (check 2), `:448-455` the ceiling (check 3), `:459-464`
the expiry (check 4), `:468-471` `self.config.serves(...)` (check 5), `:474`
`self.check_recipient(envelope)?` (check 6), `:480-486` the response-authorization presence
(check 7), `:491-512` the replay and nonce windows (checks 8 and 9), `:517-522` the
authorization vector (check 10). Each failure returns immediately.

**Check 1 — the wire-version gate is at runtime, not only at construction.**
`crates/octo-protocol/src/envelope.rs:127-141` `verify_version` returns `Ok(())` only for
`VERSION_TAG_V2` and `Err(UnsupportedVersion)` for V1 and for any other value; RFC-0875 §Algorithms
(check 1) requires exactly that, and `admit` calls it first (`dispatch.rs:441`).

**Check 5 fails closed on an unserved kind.**
`crates/octo-protocol/src/dispatch.rs:468-471` returns `ProtocolError::UnknownPayloadKind`, as
RFC-0875 §Algorithms (check 5) requires.

**Checks 8 and 9 and the reservation are one atomic operation under one lock (Rule G5.15).**
`crates/octo-protocol/src/dispatch.rs:491-512`: a single `self.cache.lock()` scope performs the
envelope-id lookup, the nonce lookup, and the recording of **both** reservations; the lock is
released before check 10 runs; on an authorization failure both reservations are released
(`:517-522`, `release_envelope_id` / `release_nonce`, `:253-263`). RFC-0875 Rule G5.15: "Checks 8
and 9 and the recording of the envelope id and the `(from_did, nonce)` pair MUST be performed
**under one lock**, as a single operation. A receiver MUST reserve the envelope id and the nonce
pair before the authorization check, and MUST release the reservation if the authorization check
fails." — satisfied.

**Check 10 refuses an empty authorization vector (Rule G5.10).**
`crates/octo-protocol/src/dispatch.rs:543-551` `verify_authorization` returns
`AuthorizationFailed("envelope carries no authorization")` before the signature loop; and
`verify_all` (`:354-401`) verifies every `Authorization::Signature` (logical AND) and nothing
else — a `Capability`/`Proof` is accepted on presence only, which is what RFC-0875 Rule G5.10
prescribes ("Check 10 verifies every `Authorization::Signature` in the envelope, and nothing
else").

**Check 2 is a shape check, and the code says so.**
`crates/octo-protocol/src/dispatch.rs:443-448` and its comment: "This is a _shape_ check: the
canonical form and the signature form are syntactically identical, so it cannot detect a form
mismatch and does not claim to." — matches RFC-0875 §Algorithms verbatim. (The retired-spelling
acceptance is a separate matter; see F-04.)

**Check 6 — `Direct` is compared as 32 raw bytes; `Domain`, `Broadcast` and any other `Direct`
are refused without a comparison.**
`crates/octo-protocol/src/dispatch.rs:567-595`: `RecipientRef::Direct(target) if *target ==
local_node_id => Ok(())`; another `Direct` → `InvalidRecipient`; `Domain` → `InvalidRecipient`
with no comparison performed; `Broadcast` → `InvalidRecipient`. RFC-0875 Rule G5.11 as amended
by RFC-0876 Rule G5.20 requires exactly this ("Every other recipient form — including any
other `Direct`, a `Domain`, a `Broadcast`, and a `Named` slot naming another node — MUST be
refused with `ProtocolError::InvalidRecipient`").

**Check 6 — a receiver with no node id refuses every inbound envelope (Rule G5.12).**
`crates/octo-protocol/src/dispatch.rs:567-571`: the `let Some(local_node_id) = self.config.node_id
else { return Err(ProtocolError::InvalidRecipient("this receiver has no node id, so it admits no
inbound envelope")) }` — the `if let Some(…)` escape hatch RFC-0875 §Algorithms names as the
pre-amendment defect is gone. (The construction-time reporting half is F-02.)

**Check 6 — the `Named` slot: retired spellings refused by name before any comparison, the
request-only role gate, then a raw-byte comparison against the receiver's own canonical DID.**
`crates/octo-protocol/src/dispatch.rs:606-654`, in this order: the retired base32 spelling is
refused via `parse_identity_did` → `DidError::LegacyFormExpired` (`:611-621`); the legacy hex
spellings are refused via `legacy_hex_did_to_key` (`:625-631`); the response-kind role gate
refuses a `Named` slot on a response (`:634-640`); and only then is the comparison
`did.as_str() == expected_canonical_did.as_str()` performed (`:646`) — a raw-byte comparison,
with no canonicalization. RFC-0876 Rule G5.18 requires precisely this sequence ("The comparison
is performed on the **raw bytes** of the slot … **before any canonicalization** … A receiver MUST
refuse a retired spelling **before** any comparison"), and RFC-0876 Rule G5.20 admits `Named`
only on a request.

**The signature is verified against the key named by `signer_did`, and the preimage binds
`from_did`.**
`crates/octo-protocol/src/dispatch.rs:363-368` builds the preimage as
`signature_preimage(&envelope.envelope_id, envelope.from_did.as_str(), &envelope.payload)` and
passes `signer_did` to `verify_authorization_signature`
(`crates/octo-protocol/src/authorization.rs:175-201`), which base58-decodes the `signer_did`
payload and requires exactly 32 bytes. RFC-0872 §Data Structures: "`Authorization::Signature.signer_did`
| `IdentityForm::SignatureDid` | `base58btc(public_key)` | Same: the verifying key is recovered
from this field." — conformant.

**The envelope id is computed with the authorization cleared (Rule G5.17 / RFC-0872 Rule G5.5).**
`crates/octo-protocol/src/signing.rs:43-50` `compute_envelope_id` clears the authorization
before hashing; `build_response_envelope` (`crates/octo-protocol/src/node.rs:592-620`) builds the
unsigned envelope first and signs over the id computed in phase 1. RFC-0872 Rule G5.5: "The
response's `envelope_id` MUST be computed over the response envelope with `authorization` cleared
and `envelope_id` zeroed, per RFC-0871 §Algorithms — that is, in phase 1 of A5, before the
authorization exists."

**The response envelope is addressed to the requester's node id and carries its own
authorization.**
`crates/octo-protocol/src/node.rs:573` recovers the requester via
`node_id_from_signature_did(&request.from_did)` and `:594-599` addresses
`RecipientRef::Direct(requester_node_id.0)`; `:609-617` sets
`authorization = vec![Authorization::Signature { signer_did: from_did, sig }]`. RFC-0872 Rule
G5.1 ("The response is addressed to `RecipientRef::Direct` of the requester's node id, recovered
from `req.from_did`") and Rule G5.4 ("A response MUST carry at least one authorization").

**The response nonce is the content-derived one (RFC-0872 Rule G5.2 / A5).**
`crates/octo-protocol/src/node.rs:578-584` calls
`crate::signing::response_nonce(responder_node_id, &request.envelope_id, &response_payload_kind,
&response_payload)`, keyed under `DOMAIN_RESPONSE_NONCE`
(`crates/octo-protocol/src/signing.rs:52-58`).

**The four specialized nodes run the check set before their handler.**
`crates/octo-wallet-node/src/node.rs:256`, `crates/octo-capability-issuer-node/src/node.rs:262`,
`crates/octo-reputation-anchor-node/src/node.rs:248`,
`crates/octo-identity-resolver-node/src/node.rs:435` — each `handle_envelope` begins with
`self.dispatcher.admit(envelope)?` and routes by payload kind afterwards. RFC-0875 §Implementation
Phases, Phase 2: "The four specialized nodes call `admit` before their handler dispatch."

**The receiver path installs the node's own dispatcher (Rule G5.12, second paragraph) — with the
exception recorded in F-03.**
`crates/octo-wallet-node/src/node.rs:417-432`, `crates/octo-capability-issuer-node/src/node.rs:405-419`,
`crates/octo-reputation-anchor-node/src/node.rs:386-400`, `crates/octo-identity-resolver-node/src/node.rs:629-643`
— every `self_clone_to_receiver` installs `dispatcher_for(&node.config)`, whose served-kind list
is `served_kinds_with_responses(<the node's request kinds>)` — non-empty — and whose TTL ceiling
is the node's own `MAX_TTL_SECS`. The `node_id` half fails only when the node has no identity
(F-03).

**The served-kind list carries the matching response kinds (RFC-0872 Rule G5.6).**
`crates/octo-protocol/src/payload_kind.rs:781-789` `served_kinds_with_responses` adds
`response_kind_for(kind)` for each request kind, and each node's `dispatcher_for` uses it
(`crates/octo-wallet-node/src/node.rs:154-156`,
`crates/octo-capability-issuer-node/src/node.rs:148-150`,
`crates/octo-reputation-anchor-node/src/node.rs:134-136`,
`crates/octo-identity-resolver-node/src/node.rs:217-219`). RFC-0872 §Implementation Phases,
Phase 2 records this landing: "**Landed by mission `0872a`**, through `served_kinds_with_responses`
at each node's dispatcher config rather than in the announce's role list — a response kind is not
a role."

**The response-kind registry is complete, and the response-authorization rule is scoped to
response kinds.**
`crates/octo-protocol/src/payload_kind.rs:715-733` `RESPONSE_PAYLOAD_KINDS` holds 17 kinds (the
16 RFC-0872 A6 response kinds plus `QUOTA_FORWARD_REJECT`); `is_response_kind` (`:793-795`) and
`response_kind_for` (`:746-767`) drive the request→response pairing. `admit`'s check 7
(`crates/octo-protocol/src/dispatch.rs:480-486`) applies the RFC-0872 Rule G5.4 refusal to
response kinds only — RFC-0872 §Implementation Phases, Phase 2 records that scoping as
deliberate: "**Landed by mission `0872a`**, scoped to response kinds: Rule G5.4 is about
responses, and a request's authorization is the sender's business."

**The resolver's outbound hop request satisfies Rule G5.14.**
`crates/octo-identity-resolver-node/src/backend.rs:250-283`: the recipient is
`RecipientRef::Named(WireDid::new(hop_did))` (RFC-0876's form); the expiry is
`now + HOP_REQUEST_TTL_MS` — finite; the envelope is signed with the resolver's own identity
key and carries `Authorization::Signature { signer_did: from_did, sig }`; `from_did` is
`signature_did_from_key(&pk)`. RFC-0875 Rule G5.14 requires "a finite expiry within the
receiving node's ceiling, MUST carry a `Authorization::Signature` under the resolver's own key,
and MUST be addressed with a form the receiver admits".

**The `permissive()` / `test_dispatcher()` helpers are deprecated as test-only (Phase 1, first
half).**
`crates/octo-protocol/src/dispatch.rs:154-161`, `:710-719`, `:723-735` all carry
`#[deprecated(note = "test-only helper (RFC-0875 §Implementation Phases, Phase 1); install a
DispatcherConfig carrying the node's own node id and served kinds")]`. (The second half of the
same Phase-1 bullet — migrating the tree's own call sites — is F-01.)

---

## 4. SPEC OBSERVATIONS

These are tensions in the RFCs themselves, or consequences the RFCs state explicitly. They are
not code defects and are not counted in the findings table.

**S-01 — RFC-0876's `DispatcherConfig` snippet is stale relative to RFC-0875 Rule G5.12.**
RFC-0876 §Data Structures shows the field's doc comment twice — once as "TODAY's text" and once
as "after this document's amendment" — and in **both** snippets says:

> "/// `None` means "no recipient check" (the pre-RFC-0872 behaviour)."

RFC-0875 Rule G5.12 makes `None` mean the opposite — "A receiver that has no node id MUST refuse
every inbound envelope with `ProtocolError::InvalidRecipient`" — and the code implements that
(`crates/octo-protocol/src/dispatch.rs:567-571`). RFC-0876's rule (G5.18/G5.20) does not restate
the `None` semantics, so the two accepted RFCs disagree about what `None` means while the code
follows the later-coupled one. The RFC-0876 snippet should be corrected to the RFC-0875 wording.

**S-02 — the `from_did` form assignment is a sender obligation, and the receiver cannot check it.**
RFC-0872 §Data Structures binds `NodeEnvelope.from_did` to `IdentityForm::SignatureDid`, and
RFC-0875 Rule G5.13 makes it the sender's duty ("A sender MUST set `from_did` to the **signature
form** of its own key"). RFC-0875 §Algorithms is explicit that the receiver's check 2 "cannot
detect a form mismatch, and it does not claim to". So the receiver-side absence of a form check
is sanctioned, and a wrong-form `from_did` surfaces as `ProtocolError::AuthorizationFailed` at
signature verification — exactly what RFC-0872 §Error Handling predicts ("`from_did` is a
canonical DID where a signature form is required | `ProtocolError::AuthorizationFailed`
(signature verify)"). Not a finding. (The _retired-spelling_ case is different and is F-04: the
retired base32 form is a distinct, checkable shape, not the indistinguishable canonical/signature
pair.)

**S-03 — "report the misconfiguration at construction" is under-specified for a node that may
legitimately run without an identity.** RFC-0875 Phase 2 says "The nodes' constructors require
an identity for the receiver role", while the code's own rationale
(`crates/octo-capability-issuer-node/src/node.rs:88-90`) says "A node that only serves outbound
traffic may legitimately run without one". The RFC does not say how a receiver-role node and an
outbound-only node are distinguished at construction, nor whether the obligation falls on the
constructor or on the receiver-path registration. F-02 and F-03 state the code's position; the
rule as written is decidable only if the constructor requires the identity outright.

**S-04 — the check-set gap on capability/proof authorizations is a recorded future-work item, not
a defect.** RFC-0875 §Algorithms: "A capability-only envelope is admitted but is not
authenticated by this check set. A capability token that is expired, revoked, or aimed at another
key passes all ten checks." — tracked as FW-0875-6. The substrate's behaviour matches; the
finding in this report is about the module doc's A2 bullet (F-05), not about the behaviour.

**S-05 — RFC-0872 Rule G5.6's letter and its Phase-2 record differ.** The rule says the
registry's per-namespace served-kind lists "MUST gain the matching response kinds", while the
lists themselves remain request-only (e.g. `crates/octo-protocol/src/payload_kind.rs:865`,
`:965`, `:1016`; `crates/octo-wallet-node/src/lib.rs:91-97`) and the pairing is applied at the
dispatcher config instead. RFC-0872 §Implementation Phases, Phase 2 records that landing as
intentional, so the code is conformant with the record; the rule's sentence and the record are
in mild tension. Not a finding.

**S-06 — the `permissive()` served-kind list is vacuous, but only the deprecated helper produces
it.** `DispatcherConfig::serves` returns `true` for an empty list
(`crates/octo-protocol/src/dispatch.rs:183`), which RFC-0875 Rule G5.12 names as the reason an
empty list is forbidden on the receiver path. After F-01's fix the empty list is reachable only
through the deprecated, test-only helper; no live receiver path installs it. Folded into F-01
rather than raised separately.

**S-07 — RFC-0875 §Implementation Phases, Phase 2 lists the affected substrate tests by name,
and the substrate's own tests still use the deprecated helper.**
RFC-0875 names `crates/octo-protocol/tests/tv2_expired.rs`, `tv3_replay.rs`, `tv4_mixed_auth.rs`,
`tv5_router_announce.rs`, `tv7_cross_domain.rs` and `tv_0870_version_tag.rs` as tests Phase 2
must migrate. `crates/octo-protocol/tests/tv2_expired.rs:1-9` still carries
`#![allow(deprecated)]` and calls `DispatcherConfig::permissive()` (`:49`) — and because
`permissive()` has `node_id: None`, that fixture now exercises Rule G5.12's fail-closed path
rather than the expiry path it names. The test still passes because the expiry check (check 4)
precedes the recipient check (check 6), but the fixture no longer tests what its name says.
This is a test-migration observation, not a protocol defect; it is listed here because RFC-0875
makes the migration an obligation of Phase 2.

---

## 5. Commands run and results

All commands were run from `/home/mmacedoeu/_w/ai/cipherocto`. None modified the repository.

```
$ git branch --show-current
next

$ git status --short
 M crates/octo-governance/src/vote.rs
 M crates/octo-ident-storage/src/did_registry.rs
 M crates/octo-ident-storage/tests/chain_namespace.rs
 M crates/octo-ident-storage/tests/rich_document.rs
 M crates/octo-ident/src/did_forms.rs
 M crates/octo-ident/src/lib.rs
 M crates/octo-ident/src/registry.rs
 M crates/octo-identity-resolver-node/tests/resolve_with_chain.rs
 M crates/octo-protocol/src/dispatch.rs
 M crates/octo-role/src/select.rs
```

(Pre-existing dirty state; not touched by this review.)

```
$ git log --oneline -5
cd6a8610 feat(cli): the reputation commands read the form the substrate emits
399c6c8a fix(orr): close the twenty-six defects the RFC-0858 code review found
3120696c chore(spike): move the auth experiment out of the workspace and the cargo tree
d003ec9a feat(orr): implement RFC-0858 onion relay routing
0fe6586a fix(missions): the OCrypt mission's crypto instructions state a wrong nonce width and the wrong forward-secrec
```

```
$ cargo clippy -p octo-protocol --all-targets
warning: use of deprecated associated function `octo_protocol::DispatcherConfig::permissive`: test-only helper …
   --> crates/octo-protocol/tests/tv_0876_named_recipient.rs:34:27
warning: use of deprecated associated function `octo_protocol::DispatcherConfig::permissive` …
   --> crates/octo-protocol/tests/tv2_expired.rs:49:27
warning: use of deprecated associated function `octo_protocol::DispatcherConfig::permissive` …
   --> crates/octo-protocol/tests/tv_0875_admission_check_set.rs:168:27
warning: use of deprecated function `dispatch::test_dispatcher_for`: test-only helper …
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.47s
```

Result: no errors; the only warnings are the deprecated-helper uses in the crate's own tests
(evidence for S-07 / F-01).

```
$ cargo clippy -p octo-wallet-node -p octo-capability-issuer-node -p octo-reputation-anchor-node -p octo-identity-resolver-node --all-targets
warning: use of deprecated associated function `dispatch::DispatcherConfig::permissive`: test-only helper (RFC-0875 §Implementation Phases, Phase 1); install a DispatcherConfig carrying the node's own node id and served kinds   [×4 — one per node crate]
warning: `octo-wallet-node` (lib) generated 1 warning
warning: `octo-capability-issuer-node` (lib) generated 1 warning
warning: `octo-reputation-anchor-node` (lib) generated 1 warning
warning: `octo-identity-resolver-node` (lib) generated 1 warning
```

Result: no errors; four deprecation warnings — one per node crate — from the unmigrated
`default_dispatcher()` call sites (F-01). Under the repository's own lint rule
(`cargo clippy --all-targets --all-features -- -D warnings`, CLAUDE.md) these are failures.

```
$ cargo test -p octo-protocol
running 97 tests … test result: ok. 97 passed; 0 failed
running 3 tests  … test result: ok. 3 passed; 0 failed
running 1 test   … test result: ok. 1 passed; 0 failed
running 1 test   … test result: ok. 1 passed; 0 failed
running 2 tests  … test result: ok. 2 passed; 0 failed
running 5 tests  … test result: ok. 5 passed; 0 failed
running 1 test   … test result: ok. 1 passed; 0 failed
running 2 tests  … test result: ok. 2 passed; 0 failed
running 3 tests  … test result: ok. 3 passed; 0 failed; finished in 3.20s
running 8 tests  … test result: ok. 8 passed; 0 failed
running 16 tests … test result: ok. 16 passed; 0 failed
running 9 tests  … test result: ok. 9 passed; 0 failed
running 0 tests  … test result: ok. 0 passed; 0 failed
```

Result: every test passes (0 failures). Per the review's method, a passing test is not evidence
that the code agrees with the RFC; the findings above are read against the RFC text, and where a
test disagrees with the RFC it is reported (S-07).

```
$ scripts/validate_cites.sh
```

**Not run.** The repository instruction is explicit that this script runs only when the user asks
for it.

Files read (not modified): `crates/octo-protocol/src/{dispatch,error,envelope,authorization,node,signing,payload_kind,lib}.rs`;
`crates/octo-ident/src/{lib,did_forms}.rs`;
`crates/octo-{wallet-node,capability-issuer-node,reputation-anchor-node,identity-resolver-node}/src/{node,lib,backend}.rs`;
`rfcs/accepted/networking/087{1,2,3,4,5,6}-*.md`.

---

## 6. Suggested next step

Land F-01 first (it is four one-line visibility changes and it un-breaks the repository's own
`-D warnings` lint rule), then F-02 and F-03 together (they want one construction-time
`MissingIdentity` error, threaded through the three `dispatcher_for` builders), then F-04 (one
explicit `did:octo:b` rejection in `validate_canonical_did` plus two doc corrections). The nine
LOW findings are doc-only and can ride along with the same changes.
