//! Envelope dispatch (RFC-0871 §Algorithms, envelope receive flow, amended by
//! RFC-0875 and RFC-0876).
//!
//! The acceptance check set is exposed as one additive method,
//! [`ReferenceDispatcher::admit`] (RFC-0875 Rule G5.9). It is the ordered
//! sequence of ten checks, and an envelope is rejected at the first check that
//! fails:
//!
//! | # | Check | Fails with |
//! | - | ----- | ---------- |
//! | 1 | the wire version is the current one (`VERSION_TAG_V2`) | `UnsupportedVersion` |
//! | 2 | `from_did` is a syntactically well-formed DID | `InvalidDid` |
//! | 3 | `expires_at_unix_ms` does not exceed the TTL ceiling | `TtlCeilingExceeded` |
//! | 4 | the envelope has not expired | `Expired` |
//! | 5 | `payload_kind` is one the receiver serves | `UnknownPayloadKind` |
//! | 6 | the recipient is this receiver (RFC-0876 Rule G5.20) | `InvalidRecipient` |
//! | 7 | a response carries at least one authorization | `AuthorizationFailed` |
//! | 8 | the envelope id has not been seen | `ReplayDetected` |
//! | 9 | the `(from_did, nonce)` pair has not been seen | `NonceReuse` |
//! | 10 | the authorization vector is not empty and every signature verifies | `AuthorizationFailed` |
//!
//! `dispatch` is `admit` followed by the echo handler, so a node with its own
//! handlers calls `admit` first and dispatches by payload kind afterwards.
//!
//! ## What check 10 does — and what it does not (RFC-0875 Rule G5.10)
//!
//! Check 10 verifies every `Authorization::Signature` in the envelope and
//! **nothing else**. A `Capability`, a `Proof` or a `ThresholdSignature`
//! authorization is **not** verified by this check set: a capability-only
//! envelope is admitted, and the consuming handler must verify that
//! authorization itself (RFC-0957 / RFC-0958). What the check set does refuse
//! is an envelope whose authorization vector is **empty** — the vector is
//! computed with the authorization cleared, so an authorization-stripped copy
//! of a captured envelope keeps the original's id and nonce and would
//! otherwise pass the check vacuously.
//!
//! ## Adversary coverage (RFC-0871 §Adversary Analysis)
//!
//! - A1 replay attack → seen-set + per-sender nonce + TTL, reserved under one
//!   lock (RFC-0875 Rule G5.15).
//! - A2 capability forgery → **not** stopped by `verify_all`: a capability,
//!   proof or threshold-signature authorization is accepted on presence, and
//!   the consuming handler must verify it (RFC-0957 / RFC-0958; RFC-0875
//!   Rule G5.10).
//! - A3 cross-domain trust escalation → out of scope for the dispatcher;
//!   enforced at the `payload_kind` → trust_root lookup in the production
//!   node wiring.
//! - A4 TTL manipulation → ceiling clamp at `DispatcherConfig::max_ttl_secs`
//!   (the node's configured TTL ceiling, RFC-0875 Rule G5.12).
//! - A5 payload kind spoofing → `UnknownPayloadKind` fail-closed.
//! - A6 authorization composition attack → `verify_all` logical-AND.
//! - A7 DID spoofing via legacy form → **out of scope for the check set**:
//!   check 2 is a shape check only, and cannot detect a form mismatch
//!   (RFC-0875 §Algorithms). The form rules live at RFC-0873 Rule F8 and at
//!   the boundary that owns the field.

use std::collections::{HashMap, HashSet};

use borsh::{BorshDeserialize, BorshSerialize};

use crate::authorization::{verify_authorization_signature, Authorization};
use crate::envelope::NodeEnvelope;
use crate::error::ProtocolError;
use crate::payload_kind::PayloadKindId;
use crate::signing::signature_preimage;
use octo_time::wall::WallClock;

/// Output of dispatching a validated envelope to its payload handler.
///
/// Concrete payload-decoded types live in downstream crates (e.g.,
/// `IdentityResolveResult`, `WalletSignResponse`); this crate returns the
/// raw borsh-serialized payload bytes + the response envelope skeleton so
/// downstream code can fill in the payload_kind-specific fields.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct HandlerOutput {
    /// Borsh-serialized response envelope body (caller-decodes).
    ///
    /// After mission `0957-f-v2-bundle-cutover` this is typically the V2
    /// bundle envelope (`CapabilityBundleV2Envelope::canonical_ser()`) bytes.
    /// Decoders MUST start by checking the 16-byte
    /// `CIPHEROCTO_V2_BUNDLE_PREFIX` prefix. `None` means the handler had no
    /// response, only a local effect.
    pub response_payload: Option<Vec<u8>>,
    /// Which payload kind `response_payload` is (RFC-0871 §Response
    /// convention). Lets a caller route a reply without re-sniffing bytes.
    pub response_payload_kind: Option<crate::PayloadKindId>,
    /// Human-readable note for logs. **Never on the wire** — a note is for the
    /// operator, and anything derived from it must not reach a peer.
    pub note: Option<String>,
}

impl HandlerOutput {
    /// Empty output (no response, no local effect).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build a response payload plus the payload kind it is.
    #[must_use]
    pub fn response(payload: Vec<u8>, payload_kind: crate::PayloadKindId) -> Self {
        Self {
            response_payload: Some(payload),
            response_payload_kind: Some(payload_kind),
            note: None,
        }
    }

    /// Attach a note (for logs).
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// The verified signer surfaced by [`ReferenceDispatcher::admit_with_signer`]
/// (RFC-0981 Rule D4a).
///
/// `verify_all` derives a signer key for each `Authorization::Signature` it
/// verifies; for a kind in `authorization_signature_only_kinds` D3 makes that
/// vector exactly one `Signature`, so the signer is singular. This struct
/// carries the verifying `signer_did` (a `WireDid`), which is what
/// `node_id_from_signature_did` consumes for the handler-level sender binding
/// of D4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedSigner {
    /// The verifying authorization's `signer_did`.
    pub signer_did: octo_ident::WireDid,
}

/// Per-node-type configuration supplied by `RouterAnnouncePayload` (RFC-0871
/// §Adversary Analysis A3 + A4).
#[derive(Clone, Debug)]
pub struct DispatcherConfig {
    /// Maximum TTL a peer may set in `expires_at_unix_ms`, in seconds.
    pub max_ttl_secs: u64,
    /// Payload kinds this dispatcher serves. Any incoming envelope with a
    /// `payload_kind` outside this list fails closed
    /// (`ProtocolError::UnknownPayloadKind`).
    pub served_kinds: Vec<PayloadKindId>,
    /// Payload kinds whose authorization vector must be **exactly one**
    /// verifying `Authorization::Signature` and nothing else (RFC-0981 Rule D3).
    ///
    /// Supplied at construction by the receiver's own code; this crate
    /// hardcodes no UUID list (RFC-0981 §Roles and Authorities). A kind outside
    /// this set keeps RFC-0875 Rule G5.10's delegation unchanged. An empty set
    /// (the four specialized nodes) leaves G5.10 unchanged for every kind.
    pub authorization_signature_only_kinds: Vec<PayloadKindId>,
    /// This node's own node id, when the dispatcher knows it.
    ///
    /// The node id IS the node's public key, so the node's canonical DID is
    /// a pure function of it: `canonical_did_from_key(node_id)`. The
    /// dispatcher derives its canonical DID and carries no second field for
    /// it — a second statement of "who am I" could disagree with the first.
    ///
    /// With this field set, the dispatcher rejects any envelope whose
    /// recipient is not `RecipientRef::Direct(this node's id)` or
    /// `RecipientRef::Named(this node's own canonical DID)` on a request; a
    /// request addressed to a `Named` slot naming another node, a `Domain`,
    /// and a `Broadcast` are all refused with `ProtocolError::InvalidRecipient`
    /// (RFC-0876 Rule G5.18, RFC-0875 Rule G5.11 as amended by RFC-0876
    /// Rule G5.20).
    ///
    /// `None` means the receiver has **no node id**, and a receiver with no
    /// node id refuses **every** inbound envelope with
    /// `ProtocolError::InvalidRecipient` (RFC-0875 Rule G5.12). The name of
    /// a constructor that leaves it unset — `permissive()` — describes the
    /// *configuration* it carries, not the verdicts it produces.
    pub node_id: Option<[u8; 32]>,
    /// Payload kinds a `RecipientRef::Broadcast` envelope may carry
    /// (RFC-0982 Rules D1 and D2).
    ///
    /// Supplied at construction by the receiver; this crate hardcodes no
    /// UUID list. A receiver admitting broadcast frames has a non-empty
    /// `served_kinds` containing the frame's kind, so with `served_kinds`
    /// derived from the dispatch table this set is the eleven router kinds.
    /// A receiver that serves no broadcast kind leaves it empty and refuses
    /// every `Broadcast` frame.
    pub broadcast_admitted_kinds: Vec<PayloadKindId>,
    /// Operator gate for broadcast admission (RFC-0982 Rule D1c).
    ///
    /// Defaults unset: a receiver that leaves it unset refuses every
    /// `RecipientRef::Broadcast` envelope at check 6. Setting it is an
    /// operator assertion that the rules D1c gates are enabled — nothing
    /// derives it from their presence.
    pub broadcast_admission_enabled: bool,
}

impl DispatcherConfig {
    /// Permissive config: 1-hour TTL ceiling, all payload kinds served, and
    /// **no node id**.
    ///
    /// Under RFC-0875 Rule G5.12 a dispatcher with no node id refuses every
    /// inbound envelope, so this constructor is a **test-only** helper: it
    /// describes a configuration, not a set of verdicts. A receiver path
    /// installs `DispatcherConfig` carrying the node's own node id and served
    /// kinds (RFC-0875 Rule G5.12, second paragraph).
    #[must_use]
    #[deprecated(
        note = "test-only helper (RFC-0875 §Implementation Phases, Phase 1); install a DispatcherConfig carrying the node's own node id and served kinds"
    )]
    pub fn permissive() -> Self {
        Self {
            max_ttl_secs: 3600,
            served_kinds: Vec::new(),
            authorization_signature_only_kinds: Vec::new(),
            node_id: None,
            broadcast_admitted_kinds: Vec::new(),
            broadcast_admission_enabled: false,
        }
    }

    /// Declare the payload kinds admissible under `RecipientRef::Broadcast`
    /// (RFC-0982 Rule D2).
    #[must_use]
    pub fn with_broadcast_admitted_kinds(mut self, kinds: Vec<PayloadKindId>) -> Self {
        self.broadcast_admitted_kinds = kinds;
        self
    }

    /// Enable broadcast admission (RFC-0982 Rule D1c). Unset by default.
    #[must_use]
    pub fn with_broadcast_admission_enabled(mut self, enabled: bool) -> Self {
        self.broadcast_admission_enabled = enabled;
        self
    }

    /// Set this dispatcher's own node id, enabling the recipient check
    /// (RFC-0872 Rule G5.1).
    #[must_use]
    pub fn with_node_id(mut self, node_id: [u8; 32]) -> Self {
        self.node_id = Some(node_id);
        self
    }

    /// Declare the payload kinds this dispatcher serves.
    #[must_use]
    pub fn with_served_kinds(mut self, kinds: Vec<PayloadKindId>) -> Self {
        self.served_kinds = kinds;
        self
    }

    /// Declare the payload kinds whose authorization must be exactly one
    /// `Authorization::Signature` (RFC-0981 Rule D3).
    #[must_use]
    pub fn with_authorization_signature_only_kinds(mut self, kinds: Vec<PayloadKindId>) -> Self {
        self.authorization_signature_only_kinds = kinds;
        self
    }

    /// True if `kind` is in the served-kinds list (or the list is empty =
    /// permissive).
    #[must_use]
    pub fn serves(&self, kind: &PayloadKindId) -> bool {
        self.served_kinds.is_empty() || self.served_kinds.contains(kind)
    }
}

/// The seen-id set's bound: 65536 envelope ids.
///
/// The set used to be **unbounded** — `evict_expired` called `retain(|_| true)`,
/// a no-op, with a comment saying the set grows without bound. A receiver that
/// answers one request per response envelope therefore grew that set by one
/// entry per message for the process lifetime, and an id could be pre-claimed
/// for the whole of it.
pub const MAX_SEEN_ENVELOPE_IDS: usize = 65_536;

/// The fenced discovery reservation set's bound: 4096 envelope ids
/// (RFC-0982 Rule D9b, RFC-0981 FW-0981-7).
///
/// The discovery kinds' ids are reserved in a set of their own, so a
/// discovery flood evicts only discovery reservations and never a general
/// one. Like the general set, it is bounded oldest-first, and an evicted id
/// is a bounded replay window rather than a memory-exhaustion vector.
pub const MAX_SEEN_DISCOVERY_ENVELOPE_IDS: usize = 4_096;

/// Bound on the per-sender `seen_nonces` map: 65536 entries
/// (RFC-0981 FW-0981-7).
///
/// The map used to carry only a TTL retain and grew without bound within the
/// TTL window. It is now bounded oldest-first, the same shape as the seen-id
/// set.
pub const MAX_SEEN_NONCES: usize = 65_536;

/// Per-receiver validation cache: tracks seen `envelope_id`s + per-sender
/// nonces within the TTL window (RFC-0871 §Adversary Analysis A1).
#[derive(Debug, Default)]
pub struct ValidationCache {
    /// Envelope ids currently reserved or spent in the general set.
    seen_envelope_ids: HashSet<[u8; 32]>,
    /// Insertion order of the general ids, so eviction is oldest-first. An id
    /// released by [`ValidationCache::release_envelope_id`] leaves a stale
    /// slot here; it is popped in turn and its removal from the set is then a
    /// no-op, which keeps both the record and the release path O(1) amortized.
    seen_envelope_id_order: std::collections::VecDeque<[u8; 32]>,
    /// Envelope ids reserved or spent in the fenced discovery set
    /// (RFC-0982 Rule D9b). Separate from the general set so a discovery
    /// flood cannot evict a general reservation.
    seen_discovery_envelope_ids: HashSet<[u8; 32]>,
    /// Insertion order of the discovery ids, oldest-first eviction.
    seen_discovery_envelope_id_order: std::collections::VecDeque<[u8; 32]>,
    /// Kinds whose ids enter the fenced discovery set (RFC-0982 Rule D9b).
    ///
    /// Injecting the set through this builder is D9b's carrier: the cache
    /// cannot classify the kinds itself, because the normative anchor is the
    /// router's dispatch table in Layer C.
    discovery_kinds: HashSet<PayloadKindId>,
    /// `(from_did_wire, nonce) -> expires_at_unix_ms`. Keyed by
    /// `(from_did_wire, nonce)`; stored value carries the expires_at so we
    /// can evict stale entries.
    seen_nonces: HashMap<(String, [u8; 32]), u64>,
    /// Insertion order of the nonce entries, oldest-first eviction.
    seen_nonce_order: std::collections::VecDeque<(String, [u8; 32])>,
}

impl ValidationCache {
    /// Empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare the discovery kinds whose envelope ids enter the fenced
    /// reservation set (RFC-0982 Rule D9b).
    ///
    /// This builder is the set's only carrier: `ReferenceDispatcher::new`
    /// takes the cache by value, so no constructor signature changes.
    #[must_use]
    pub fn with_discovery_kinds(mut self, kinds: Vec<PayloadKindId>) -> Self {
        self.discovery_kinds = kinds.into_iter().collect();
        self
    }

    /// True when `kind` is one of the fence's discovery kinds.
    fn is_discovery_kind(&self, kind: &PayloadKindId) -> bool {
        self.discovery_kinds.contains(kind)
    }

    /// Evict entries whose `expires_at_unix_ms <= now`. Called at the start of
    /// each `dispatch` to bound cache size.
    pub fn evict_expired(&mut self, now_unix_ms: u64) {
        // The id sets carry no expiry — an id is spent for as long as the
        // receiver holds it — so they are bounded by insertion order instead,
        // in `record_envelope_id`. The no-op `retain(|_| true)` that used to
        // sit here is gone.
        //
        // Nonce cache stores expires_at alongside; evict past entries.
        self.seen_nonces
            .retain(|_, expires_at| *expires_at > now_unix_ms);
    }

    /// Returns true if `envelope_id` was already reserved or spent in
    /// **either** set (RFC-0982 Rule D9b).
    ///
    /// Lookup consults both sets, never the kind's set alone: an id recorded
    /// in the general set must still be seen by a lookup routed to the fenced
    /// set, or RFC-0875 Rule G5.16 would no longer hold for any id presented
    /// under two kinds.
    #[must_use]
    pub fn has_envelope_id(&self, envelope_id: &[u8; 32], _kind: &PayloadKindId) -> bool {
        self.seen_envelope_ids.contains(envelope_id)
            || self.seen_discovery_envelope_ids.contains(envelope_id)
    }

    /// Record `envelope_id` as seen in the set `kind` selects, evicting
    /// oldest-first past that set's bound (RFC-0982 Rule D9b).
    ///
    /// **The residual this bound introduces.** An evicted id is no longer
    /// refused, so an envelope whose id was evicted can be replayed. That is
    /// the same shape as the replay-state flood RFC-0858 states as item 13, and
    /// it is the price of bounding memory: an unbounded set is a memory-exhaustion
    /// vector, a bounded one is a bounded replay window. It is stated rather
    /// than hidden. Note that with check 1b in place an id is a commitment to
    /// the envelope's own fields, so an attacker cannot pre-claim an id a
    /// legitimate sender has not yet produced — which is what makes bounding
    /// the set safe to do at all.
    pub fn record_envelope_id(&mut self, envelope_id: [u8; 32], kind: &PayloadKindId) {
        if self.is_discovery_kind(kind) {
            if !self.seen_discovery_envelope_ids.insert(envelope_id) {
                return;
            }
            self.seen_discovery_envelope_id_order.push_back(envelope_id);
            while self.seen_discovery_envelope_id_order.len() > MAX_SEEN_DISCOVERY_ENVELOPE_IDS {
                if let Some(oldest) = self.seen_discovery_envelope_id_order.pop_front() {
                    self.seen_discovery_envelope_ids.remove(&oldest);
                }
            }
            return;
        }
        if !self.seen_envelope_ids.insert(envelope_id) {
            return;
        }
        self.seen_envelope_id_order.push_back(envelope_id);
        while self.seen_envelope_id_order.len() > MAX_SEEN_ENVELOPE_IDS {
            if let Some(oldest) = self.seen_envelope_id_order.pop_front() {
                self.seen_envelope_ids.remove(&oldest);
            }
        }
    }

    /// Returns true if `(from_did, nonce)` was already seen within TTL.
    #[must_use]
    pub fn has_nonce(&self, from_did: &str, nonce: &[u8; 32]) -> bool {
        self.seen_nonces
            .contains_key(&(from_did.to_owned(), *nonce))
    }

    /// Record `(from_did, nonce, expires_at)`, bounded oldest-first at
    /// [`MAX_SEEN_NONCES`] (RFC-0981 FW-0981-7).
    pub fn record_nonce(&mut self, from_did: &str, nonce: [u8; 32], expires_at_unix_ms: u64) {
        let key = (from_did.to_owned(), nonce);
        if self
            .seen_nonces
            .insert(key.clone(), expires_at_unix_ms)
            .is_none()
        {
            self.seen_nonce_order.push_back(key);
        }
        while self.seen_nonces.len() > MAX_SEEN_NONCES {
            let Some(oldest) = self.seen_nonce_order.pop_front() else {
                break;
            };
            self.seen_nonces.remove(&oldest);
        }
    }

    /// Release a reserved envelope id (RFC-0875 Rule G5.15), removing it from
    /// **both** sets (RFC-0982 Rule D9b).
    ///
    /// It runs on authorization failure and cannot know which set a later
    /// replay would consult, so it removes from both. The method is
    /// crate-private: the reservation is an internal state of the check set,
    /// and the cache's public surface is unchanged.
    fn release_envelope_id(&mut self, envelope_id: &[u8; 32], _kind: &PayloadKindId) {
        self.seen_envelope_ids.remove(envelope_id);
        self.seen_discovery_envelope_ids.remove(envelope_id);
    }

    /// Release a reserved `(from_did, nonce)` pair (RFC-0875 Rule G5.15).
    ///
    /// The counterpart of [`ValidationCache::release_envelope_id`], and
    /// crate-private for the same reason.
    fn release_nonce(&mut self, from_did: &str, nonce: &[u8; 32]) {
        self.seen_nonces.remove(&(from_did.to_owned(), *nonce));
    }
}

/// Envelope dispatcher (RFC-0871 §Algorithms envelope receive flow).
///
/// Sync dispatch — sufficient for unit tests, batch handlers, and static
/// analysis tooling. Production wiring (mission `0870-b` quota router
/// adoption) wraps this in `octo_transport::NetworkReceiver` for async fan-in.
pub trait EnvelopeDispatcher {
    /// Dispatch `envelope` through the full validation pipeline. Returns the
    /// handler output or a [`ProtocolError`].
    fn dispatch(&self, envelope: &NodeEnvelope) -> Result<HandlerOutput, ProtocolError>;
}

/// Reference dispatcher with injectable cache + clock + config.
pub struct ReferenceDispatcher {
    cache: parking_lot::Mutex<ValidationCache>,
    clock: Box<dyn WallClock>,
    config: DispatcherConfig,
    /// Algorithm that incoming `Authorization::Signature` signers are
    /// verified under (RFC-0009 AC#11).
    ///
    /// This is a *deployment* setting, not a per-message one, and the
    /// distinction is deliberate rather than convenient. A canonical DID names
    /// no algorithm — its payload is a bare 32 bytes — so nothing on the wire
    /// can supply one. Until a per-signer registry lands, the node resolves it
    /// once at construction and applies it to every inbound authorization.
    ///
    /// A wire field would be worse, not better: it would put the choice of
    /// verifier under the control of the party being verified.
    ///
    /// Ed25519 is the constructor default and is **not** a fallback — it is an
    /// explicit choice a deployment makes, and `with_signer_algorithm` replaces
    /// it. An algorithm absent from the registry still fails closed at verify
    /// time.
    signer_algorithm: octo_ident::AlgorithmId,
    /// Where an identity's keys are looked up, when the deployment has one.
    ///
    /// Absent by default, and the absence is meaningful rather than lazy: with
    /// no registry the dispatcher cannot tell an operational key from a
    /// stranger's, so it keeps the RFC-0976 Rule G5/G6 rule that `from_did`
    /// must name the signing key. Given one, it enforces RFC-0979 R2 — the
    /// root key must not sign envelopes — and admits a key only when the
    /// identity's document lists it as an unrevoked verification method.
    ///
    /// **A listing is written only through the root-authorized write path.**
    /// `DidDocument` still carries no authorization field; RFC-0983 instead
    /// verifies the root key's proof over the document at the storage boundary
    /// and restored RFC-0979's R7. A key is admitted here because it is
    /// *listed* in a document whose writes now require that proof; the wire
    /// route (`IDENTITY_PUBLISH_METHOD` to `RegisterHandler::handle_publication`)
    /// exists, but no non-test caller constructs a derived method and the
    /// resolver node's `write_coordinator` defaults to `None`, so the admitting
    /// branch has no node-path producer today. See RFC-0979 Q5, Q7 and Q10.
    ///
    /// The trait lives in `octo-ident` and the implementation in storage, so
    /// this crate depends on the abstraction and not on any store.
    key_registry: Option<std::sync::Arc<dyn octo_ident::DidRegistry>>,
}

impl ReferenceDispatcher {
    /// Build a reference dispatcher.
    #[must_use]
    pub fn new(
        cache: ValidationCache,
        clock: Box<dyn WallClock>,
        config: DispatcherConfig,
    ) -> Self {
        Self {
            cache: parking_lot::Mutex::new(cache),
            clock,
            config,
            signer_algorithm: octo_algo_ed25519::ed25519_algorithm_id(),
            key_registry: None,
        }
    }

    /// Give the dispatcher a source of identity documents.
    ///
    /// With one, check 10 stops requiring `from_did` to name the signing key
    /// and starts requiring the signing key to be listed as an unrevoked
    /// verification method of that identity's document — refusing the
    /// identity's own root key, which RFC-0979 R2 forbids from signing
    /// envelopes. The document is consulted, not trusted: R7's authorization is
    /// enforced at the storage boundary where a document is written
    /// (RFC-0983), and no wire path publishes a method yet (RFC-0979 Q5, Q7).
    #[must_use]
    pub fn with_key_registry(
        mut self,
        registry: std::sync::Arc<dyn octo_ident::DidRegistry>,
    ) -> Self {
        self.key_registry = Some(registry);
        self
    }

    /// Whether a key registry is wired.
    #[must_use]
    pub fn has_key_registry(&self) -> bool {
        self.key_registry.is_some()
    }

    /// Set the algorithm inbound signature authorizations verify under.
    ///
    /// Separate from `new` so the default stays explicit at the construction
    /// site and callers that *do* have a resolved algorithm are forced to say
    /// so out loud.
    #[must_use]
    pub fn with_signer_algorithm(mut self, algorithm: octo_ident::AlgorithmId) -> Self {
        self.signer_algorithm = algorithm;
        self
    }

    /// The algorithm inbound signature authorizations verify under.
    #[must_use]
    pub fn signer_algorithm(&self) -> &octo_ident::AlgorithmId {
        &self.signer_algorithm
    }

    /// Borrow the inner cache (test-only).
    #[cfg(test)]
    pub fn cache(&self) -> &parking_lot::Mutex<ValidationCache> {
        &self.cache
    }

    /// Borrow the inner clock.
    #[must_use]
    pub fn clock(&self) -> &dyn WallClock {
        &*self.clock
    }

    /// Borrow the config.
    #[must_use]
    pub fn config(&self) -> &DispatcherConfig {
        &self.config
    }

    /// Refuse a signing key the identity's document does not list.
    ///
    /// This is RFC-0979 R2's enforcement point and the admission rule for
    /// operational keys. Three outcomes, and only the middle one admits:
    ///
    /// - the key **is** the identity's root key → refused. The root derives
    ///   operational keys and signs rotation and revocation linkage; signing
    ///   envelopes with it is the exposure the derivation exists to prevent.
    /// - the key is an **unrevoked verification method** of the identity →
    ///   admitted for `Authorization::Signature` when its provenance is absent
    ///   or names `envelope-sign`; a provenance naming another purpose is
    ///   refused as `WrongPurpose`. `IDENTITY_PUBLISH_METHOD` carries the
    ///   publication route, but no non-test caller constructs a derived method
    ///   and the resolver node's write coordinator defaults to `None`, so this
    ///   branch is unreachable through a node path today (RFC-0979 Q5, Q10).
    /// - anything else → refused: a revoked method, a wrong-purpose method, a
    ///   key that is not in the document, or an identity with no document at
    ///   all.
    ///
    /// The middle branch reads the document; the root-key authorization R7
    /// requires is enforced where the document is written (RFC-0983), not here.
    fn check_key_binding(
        &self,
        registry: &std::sync::Arc<dyn octo_ident::DidRegistry>,
        envelope: &NodeEnvelope,
        signer_did: &octo_ident::WireDid,
        signer_key: &[u8; 32],
    ) -> Result<(), ProtocolError> {
        // `from_did` may name the identity in either spelling, and the two are
        // syntactically identical (RFC-0872 Rule G1.2), so the registry is
        // asked both ways: first treating the payload as the canonical hash it
        // is in the canonical form, then as the key it is in the signature
        // form. Both miss → unknown identity, which refuses.
        let payload = crate::authorization::did_payload(&envelope.from_did)?;
        let as_key = octo_ident::registry::canonical_hash_for_key(&payload);
        let resolved = match registry.resolve(&payload) {
            Ok(Some(doc)) => Some(doc),
            Ok(None) => registry
                .resolve(&as_key)
                .map_err(|e| ProtocolError::AuthorizationFailed(format!("key registry: {e}")))?,
            Err(e) => {
                return Err(ProtocolError::AuthorizationFailed(format!(
                    "key registry: {e}"
                )))
            }
        };
        let Some(doc) = resolved else {
            return Err(ProtocolError::SignerNotBound {
                from_did: envelope.from_did.as_str().to_owned(),
                signer_did: signer_did.as_str().to_owned(),
                binding: crate::error::SignerBinding::UnknownIdentity,
            });
        };

        let binding = if doc.public_key == *signer_key {
            crate::error::SignerBinding::RootKey
        } else {
            match doc
                .verification_methods
                .iter()
                .find(|method| method.public_key.as_slice() == signer_key.as_slice())
            {
                Some(method) if method.revoked_at.is_some() => {
                    crate::error::SignerBinding::RevokedMethod
                }
                Some(method) => {
                    // RFC-0983 §W8: an unrevoked verification method is
                    // admitted for `Authorization::Signature` only when its
                    // derivation provenance, if any, names `envelope-sign`.
                    // A method with `derivation: None` is not a derived key
                    // and is not subject to the purpose check.
                    if let Some(provenance) = method.derivation {
                        if provenance.purpose
                            != octo_ident::operational_key::OperationalPurpose::EnvelopeSign
                        {
                            return Err(ProtocolError::SignerNotBound {
                                from_did: envelope.from_did.as_str().to_owned(),
                                signer_did: signer_did.as_str().to_owned(),
                                binding: crate::error::SignerBinding::WrongPurpose,
                            });
                        }
                    }
                    return Ok(());
                }
                None => crate::error::SignerBinding::Unbound,
            }
        };

        Err(ProtocolError::SignerNotBound {
            from_did: envelope.from_did.as_str().to_owned(),
            signer_did: signer_did.as_str().to_owned(),
            binding,
        })
    }

    /// Verify ALL `Authorization`s in the envelope (logical AND, RFC-0871
    /// §Adversary Analysis A6). Returns `Ok(())` only if every authorization
    /// verifies; any failure surfaces `ProtocolError::AuthorizationFailed`.
    pub fn verify_all(&self, envelope: &NodeEnvelope) -> Result<(), ProtocolError> {
        self.verify_all_signer(envelope).map(|_| ())
    }

    /// The signer-returning form of [`Self::verify_all`] (RFC-0981 D4a).
    ///
    /// Returns the verified `signer_did` when the envelope carries exactly one
    /// verified `Authorization::Signature`. For a non-strict kind carrying
    /// multiple signatures this returns the first verified signer; for a
    /// signature-less (e.g. capability-only) non-strict envelope it returns
    /// `Ok(None)`. D3 makes the strict set singular before this point.
    fn verify_all_signer(
        &self,
        envelope: &NodeEnvelope,
    ) -> Result<Option<octo_ident::WireDid>, ProtocolError> {
        let mut verified_signer: Option<octo_ident::WireDid> = None;
        for auth in &envelope.authorization {
            match auth {
                Authorization::Signature { signer_did, sig } => {
                    let preimage = signature_preimage(
                        &envelope.envelope_id,
                        envelope.from_did.as_str(),
                        &envelope.payload,
                    );
                    verify_authorization_signature(
                        &self.signer_algorithm,
                        signer_did,
                        &preimage,
                        sig,
                    )?;
                    // RFC-0976 Rule G5/G6: `from_did` is an asserted echo and
                    // must name the key that signed. The comparison is by key,
                    // so both spellings of that key are accepted — the
                    // signature form (the payload is the key) and the canonical
                    // form (the payload is a hash of it). It is not string
                    // equality, which would refuse a canonical sender naming a
                    // signature-form signer.
                    //
                    // This check used to be absent. Every signing site in the
                    // tree sets `signer_did` to `from_did`, so the convention
                    // held by construction and RFC-0872 records it as "a
                    // de-facto convention, enforced nowhere". Nothing stopped
                    // any key from signing an envelope claiming any sender.
                    //
                    // **With a key registry the rule changes shape.** `from_did`
                    // then names an *identity*, and the signing key must be
                    // listed as an unrevoked verification method of that
                    // identity's document — which is what would make RFC-0979's
                    // operational keys usable. The rule is not deleted, it is
                    // replaced by a stronger one. The stronger rule is a lookup:
                    // R7's root-key authorization is enforced at the storage
                    // boundary where the document is written (RFC-0983), and the
                    // wire route `IDENTITY_PUBLISH_METHOD` carries the
                    // publication request to `RegisterHandler::handle_publication`;
                    // no non-test caller constructs a derived method and the
                    // resolver node's write coordinator defaults to `None`
                    // (RFC-0979 Q5, Q7), so a node-generated operational key is
                    // refused as `Unbound` or `UnknownIdentity` (Q10).
                    let signer_key = crate::authorization::did_payload(signer_did)?;
                    if let Some(registry) = &self.key_registry {
                        self.check_key_binding(registry, envelope, signer_did, &signer_key)?;
                    } else {
                        let names_signer = envelope.from_did.as_str() == signer_did.as_str()
                            || envelope.from_did
                                == octo_ident::did_forms::canonical_did_from_key(&signer_key);
                        if !names_signer {
                            return Err(ProtocolError::SenderSignerMismatch {
                                from_did: envelope.from_did.as_str().to_owned(),
                                signer_did: signer_did.as_str().to_owned(),
                            });
                        }
                    }
                    if verified_signer.is_none() {
                        verified_signer = Some(signer_did.clone());
                    }
                }
                Authorization::Capability(_token) => {
                    // RFC-0957 attenuation + caveat verification lives in
                    // `crates/octo-cap-macaroon/` (mission
                    // `0957-ext-macaroon-crate`). Layer 1 placeholder: accept
                    // presence, defer to extension on dispatch.
                }
                Authorization::Proof(_proof) => {
                    // RFC-0958 verification lives in `crates/octo-cap-zk/`.
                }
                Authorization::ThresholdSignature { signers, sig } => {
                    // BLS verification lives in
                    // `crates/octo-cap-threshold-mpc/` (RFC-0871
                    // §Future Work). Layer 1 placeholder: structural check
                    // that at least one signer is present.
                    if signers.is_empty() {
                        return Err(ProtocolError::AuthorizationFailed(
                            "threshold signature has empty signers list".to_owned(),
                        ));
                    }
                    let _ = sig; // suppress unused
                }
                Authorization::Raw {
                    discriminator,
                    body: _,
                } => {
                    // Fail-closed: no handler registry exists in this crate
                    // today, so a `Raw` authorization is always refused
                    // (RFC-0875 Rule G5.10 leaves the escape hatch to the
                    // owning specification).
                    return Err(ProtocolError::UnknownAuthDiscriminator(*discriminator));
                }
            }
        }
        Ok(verified_signer)
    }

    /// Run the acceptance check set (RFC-0875 Rule G5.9) and return `Ok(())`
    /// only if the envelope is admissible.
    ///
    /// The check set is the ordered sequence of the ten checks listed in
    /// §RFC-0875 §Algorithms, and the envelope is rejected at the **first**
    /// check that fails:
    ///
    /// 1. the wire version (`VERSION_TAG_V2`);
    /// 2. the `from_did` shape;
    /// 3. the TTL ceiling;
    /// 4. the expiry;
    /// 5. the served payload kind;
    /// 6. the recipient (RFC-0875 Rule G5.11 as amended by RFC-0876 Rule
    ///    G5.20);
    /// 7. the authorization presence of a response (RFC-0872 Rule G5.4);
    /// 8. the envelope-id replay window;
    /// 9. the `(from_did, nonce)` window;
    /// 10. the authorization vector — not empty, and every signature in it
    ///     verifies (RFC-0875 Rule G5.10).
    ///
    /// `dispatch` is `admit` followed by the handler step. A node whose
    /// handlers are not the dispatcher's echo handler calls `admit` first and
    /// then dispatches by payload kind.
    ///
    /// **The replay reservation is atomic (RFC-0875 Rule G5.15).** Checks 8
    /// and 9 and the recording of the envelope id and the nonce happen under
    /// **one** lock, before the authorization check, so that two concurrent
    /// copies of one envelope cannot both reach a handler. If the
    /// authorization check fails, the reservation is released and the
    /// envelope id is admissible again — a forged envelope never consumes a
    /// legitimate envelope's id.
    pub fn admit(&self, envelope: &NodeEnvelope) -> Result<(), ProtocolError> {
        self.admit_impl(envelope, false).map(|_| ())
    }

    /// Run the acceptance check set and return the verified signer
    /// (RFC-0981 Rule D4a).
    ///
    /// Identical to [`Self::admit`], except that it requires a verified
    /// `Authorization::Signature` and surfaces its `signer_did` as a
    /// [`VerifiedSigner`]. A kind outside `authorization_signature_only_kinds`
    /// that carries only a `Capability`/`Proof` has no verified signer, so this
    /// method refuses it with `AuthorizationFailed` while [`Self::admit`] keeps
    /// G5.10's delegation for that kind.
    pub fn admit_with_signer(
        &self,
        envelope: &NodeEnvelope,
    ) -> Result<VerifiedSigner, ProtocolError> {
        match self.admit_impl(envelope, true)? {
            Some(signer_did) => Ok(VerifiedSigner { signer_did }),
            None => Err(ProtocolError::AuthorizationFailed(
                "admitted envelope carries no verified signature signer".to_owned(),
            )),
        }
    }

    fn admit_impl(
        &self,
        envelope: &NodeEnvelope,
        require_signer: bool,
    ) -> Result<Option<octo_ident::WireDid>, ProtocolError> {
        let now_unix_ms = self.clock.unix_millis();

        // Check 1 — the wire-version gate (RFC-0871 §14.1). A received
        // envelope is borsh-decoded and bypasses the construction-time
        // validation, so the runtime gate belongs here.
        envelope.verify_version()?;

        // Check 1b — the envelope-id recomputation. The id is a commitment to
        // every other field: `compute_envelope_id` hashes the envelope with the
        // id zeroed and the authorization cleared. Without this check the
        // signature at check 10 is computed over a **claimed** digest, so
        // `nonce`, `expires_at_unix_ms`, `to_node_id`, `payload_kind` and
        // `version_tag` are unauthenticated, and a captured signed envelope can
        // be re-addressed or re-kinded and still verify.
        //
        // It runs here, before the replay reservation and before the
        // authorization vector is trusted, so a forged id never occupies a
        // seen-set slot and never reaches a handler.
        let computed_id = crate::signing::compute_envelope_id(envelope);
        if computed_id != envelope.envelope_id {
            return Err(ProtocolError::EnvelopeIdMismatch {
                claimed: envelope.envelope_id,
                computed: computed_id,
            });
        }

        // Check 2 — the `from_did` shape check. This is a *shape* check: the
        // canonical form and the signature form are syntactically identical,
        // so it cannot detect a form mismatch and does not claim to.
        crate::validate_canonical_did(envelope.from_did.as_str())?;

        // Check 3 — the TTL ceiling clamp (RFC-0871 §Adversary Analysis A4).
        if envelope.exceeds_ttl_ceiling(now_unix_ms, self.config.max_ttl_secs) {
            return Err(ProtocolError::TtlCeilingExceeded {
                requested_unix_ms_offset_secs: (envelope
                    .expires_at_unix_ms
                    .saturating_sub(now_unix_ms))
                    / 1000,
                ceiling_secs: self.config.max_ttl_secs,
            });
        }

        // Check 4 — the expiry check (RFC-0871 §Test Vectors TV2).
        if envelope.is_expired(now_unix_ms) {
            return Err(ProtocolError::Expired {
                now_unix_ms,
                expires_at_unix_ms: envelope.expires_at_unix_ms,
            });
        }

        // Check 5 — the payload-kind served check (RFC-0871 §Adversary
        // Analysis A5).
        if !self.config.serves(&envelope.payload_kind) {
            return Err(ProtocolError::UnknownPayloadKind(envelope.payload_kind.0));
        }

        // Check 6 — the recipient check (RFC-0875 Rule G5.11 as amended by
        // RFC-0876 Rule G5.20).
        self.check_recipient(envelope)?;

        // Check 7 — a response must carry at least one authorization
        // (RFC-0872 Rule G5.4). A response with no authorization is not a
        // statement by the responder. The rule is scoped to response kinds:
        // a request's authorization rules are the sender's business.
        if envelope.authorization.is_empty()
            && crate::payload_kind::is_response_kind(&envelope.payload_kind)
        {
            return Err(ProtocolError::AuthorizationFailed(
                "response envelope carries no authorization".to_owned(),
            ));
        }

        // Checks 8 and 9 — the replay window and the nonce window — together
        // with the reservation, under ONE lock and as ONE operation
        // (RFC-0875 Rule G5.15).
        {
            let mut cache = self.cache.lock();
            cache.evict_expired(now_unix_ms);
            if cache.has_envelope_id(&envelope.envelope_id, &envelope.payload_kind) {
                return Err(ProtocolError::ReplayDetected(envelope.envelope_id));
            }
            if cache.has_nonce(envelope.from_did.as_str(), &envelope.nonce) {
                return Err(ProtocolError::NonceReuse {
                    from_did: envelope.from_did.as_str().to_owned(),
                    nonce: envelope.nonce,
                });
            }
            // Reserve the envelope id and the nonce before the authorization
            // check: a concurrent duplicate sees the reservation and is
            // refused with `ReplayDetected`.
            cache.record_envelope_id(envelope.envelope_id, &envelope.payload_kind);
            cache.record_nonce(
                envelope.from_did.as_str(),
                envelope.nonce,
                envelope.expires_at_unix_ms,
            );
        }

        // Check 10 — the authorization vector (RFC-0875 Rule G5.10). The
        // verification runs outside the cache lock; a failure releases the
        // reservation taken above.
        let verified_signer = match self.verify_authorization(envelope) {
            Ok(signer) => signer,
            Err(err) => {
                let mut cache = self.cache.lock();
                cache.release_envelope_id(&envelope.envelope_id, &envelope.payload_kind);
                cache.release_nonce(envelope.from_did.as_str(), &envelope.nonce);
                return Err(err);
            }
        };
        if require_signer && verified_signer.is_none() {
            let mut cache = self.cache.lock();
            cache.release_envelope_id(&envelope.envelope_id, &envelope.payload_kind);
            cache.release_nonce(envelope.from_did.as_str(), &envelope.nonce);
            return Err(ProtocolError::AuthorizationFailed(
                "admitted envelope carries no verified signature signer".to_owned(),
            ));
        }

        Ok(verified_signer)
    }

    /// Check 10 — the authorization vector (RFC-0875 Rule G5.10), amended by
    /// RFC-0981 Rule D3 for kinds in `authorization_signature_only_kinds`.
    ///
    /// An **empty** authorization vector is refused: the envelope id is
    /// computed with the authorization cleared, so an authorization-stripped
    /// copy of a captured envelope carries the original's id and nonce and
    /// would otherwise pass the check vacuously.
    ///
    /// For a `payload_kind` in `authorization_signature_only_kinds` the vector
    /// MUST be **exactly one** `Authorization::Signature` and carry no other
    /// entry of any kind (RFC-0981 D3): empty, cardinality > 1, or any
    /// `Capability` / `Proof` / `ThresholdSignature` beside or instead of it is
    /// refused `AuthorizationFailed`. A kind outside the set keeps G5.10's
    /// delegation: every `Authorization::Signature` must verify, and a
    /// `Capability`, a `Proof` or a `ThresholdSignature` is **not** verified
    /// here.
    fn verify_authorization(
        &self,
        envelope: &NodeEnvelope,
    ) -> Result<Option<octo_ident::WireDid>, ProtocolError> {
        if envelope.authorization.is_empty() {
            return Err(ProtocolError::AuthorizationFailed(
                "envelope carries no authorization".to_owned(),
            ));
        }
        // RFC-0982 Rule D3: for an envelope admitted under D1, the
        // authorization arm reads `broadcast_admitted_kinds` and MUST NOT read
        // `served_kinds`. A non-broadcast envelope keeps RFC-0981 D3's
        // construction-supplied signature-only set.
        let signature_only = if matches!(
            envelope.to_node_id,
            crate::recipient::RecipientRef::Broadcast
        ) {
            self.config
                .broadcast_admitted_kinds
                .contains(&envelope.payload_kind)
        } else {
            self.config
                .authorization_signature_only_kinds
                .contains(&envelope.payload_kind)
        };
        if signature_only {
            let exactly_one_signature = envelope.authorization.len() == 1
                && matches!(envelope.authorization[0], Authorization::Signature { .. });
            if !exactly_one_signature {
                return Err(ProtocolError::AuthorizationFailed(format!(
                    "payload kind {:?} requires exactly one Signature authorization and no other entry",
                    envelope.payload_kind
                )));
            }
        }
        self.verify_all_signer(envelope)
    }

    /// Check 6 — the recipient check (RFC-0875 Rule G5.11 as amended by
    /// RFC-0876 Rule G5.20).
    ///
    /// The rule is single and fail-closed, with no policy dimension: the
    /// recipient of an inbound envelope is either
    /// `RecipientRef::Direct(this receiver's node id)`, compared as 32 raw
    /// bytes, or `RecipientRef::Named(this receiver's own canonical DID)` on a
    /// **request** (RFC-0876 Rule G5.18), compared as raw bytes against the
    /// receiver's own canonical DID. Every other form — another `Direct`, a
    /// `Domain`, a `Broadcast`, and a `Named` slot naming another node — is
    /// refused with `ProtocolError::InvalidRecipient`.
    ///
    /// A receiver with **no node id** refuses every inbound envelope
    /// (RFC-0875 Rule G5.12): it has no canonical DID to compare a `Named`
    /// slot against, and no node id to compare a `Direct` slot against.
    fn check_recipient(&self, envelope: &NodeEnvelope) -> Result<(), ProtocolError> {
        let Some(local_node_id) = self.config.node_id else {
            return Err(ProtocolError::InvalidRecipient(
                "this receiver has no node id, so it admits no inbound envelope".to_owned(),
            ));
        };
        let expected_canonical_did = crate::node::canonical_did_from_key(&local_node_id);
        match &envelope.to_node_id {
            crate::recipient::RecipientRef::Direct(target) if *target == local_node_id => Ok(()),
            crate::recipient::RecipientRef::Direct(target) => Err(ProtocolError::InvalidRecipient(
                format!("envelope addressed to node {target:?}, not to this node"),
            )),
            crate::recipient::RecipientRef::Named(did) => {
                self.check_named_recipient(envelope, did, &expected_canonical_did)
            }
            crate::recipient::RecipientRef::Domain(did) => {
                Err(ProtocolError::InvalidRecipient(format!(
                    "envelope addressed to the domain scope {}, not to this node",
                    truncate_did(did.as_str())
                )))
            }
            crate::recipient::RecipientRef::Broadcast => self.check_broadcast_recipient(envelope),
        }
    }

    /// The broadcast branch of the recipient check (RFC-0982 Rules D1,
    /// D1a, D1b, D1c and D2).
    ///
    /// A `Broadcast` envelope is admitted only when **all** of these hold:
    ///
    /// - the receiver has a node id (D1b) — handled by the caller, which
    ///   refuses every inbound envelope when `node_id` is unset;
    /// - the receiver's `served_kinds` is **non-empty** (D1a) — an empty list
    ///   is treated as permissive by check 5, which would make D1 vacuous;
    /// - `broadcast_admission_enabled` is set (D1c) — the operator gate,
    ///   unset by default; and
    /// - the envelope's `payload_kind` is in `broadcast_admitted_kinds` and in
    ///   `served_kinds` (D1, D2).
    ///
    /// Every other Broadcast envelope is refused `InvalidRecipient`.
    fn check_broadcast_recipient(&self, envelope: &NodeEnvelope) -> Result<(), ProtocolError> {
        if self.config.served_kinds.is_empty() {
            return Err(ProtocolError::InvalidRecipient(
                "broadcast admission requires a non-empty served_kinds set (RFC-0982 D1a)"
                    .to_owned(),
            ));
        }
        if !self.config.broadcast_admission_enabled {
            return Err(ProtocolError::InvalidRecipient(
                "broadcast admission is not enabled on this receiver (RFC-0982 D1c)".to_owned(),
            ));
        }
        if self
            .config
            .broadcast_admitted_kinds
            .contains(&envelope.payload_kind)
            && self.config.served_kinds.contains(&envelope.payload_kind)
        {
            return Ok(());
        }
        Err(ProtocolError::InvalidRecipient(
            "envelope addressed to the whole mesh, and its kind is not broadcast-admitted"
                .to_owned(),
        ))
    }

    /// The named branch of the recipient check (RFC-0876 Rule G5.18).
    ///
    /// The comparison is on the **raw bytes** of the slot, against the ASCII
    /// bytes of the receiver's own canonical DID, **before any
    /// canonicalization**: a canonicalizing comparison would accept a
    /// legacy-hex spelling as an alias for the canonical DID, which
    /// RFC-0874's amended Rule F3 forbids at a migrated boundary. A retired
    /// spelling is therefore refused **before** any comparison, with a
    /// diagnostic that names the retired form.
    ///
    /// The named form is **request-only**: a response is addressed to
    /// `RecipientRef::Direct` of the requester's node id.
    fn check_named_recipient(
        &self,
        envelope: &NodeEnvelope,
        did: &octo_ident::WireDid,
        expected_canonical_did: &octo_ident::WireDid,
    ) -> Result<(), ProtocolError> {
        // The retired base32 spelling — refused by name, before any
        // comparison (RFC-0876 §Data Structures).
        if matches!(
            octo_ident::parse_identity_did(did.as_str()),
            Err(octo_ident::DidError::LegacyFormExpired)
        ) {
            return Err(ProtocolError::InvalidRecipient(format!(
                "envelope addressed to the named recipient {} in the retired base32 spelling \
                 (the vocabulary's retired-form error, DidError::LegacyFormExpired), which this \
                 boundary refuses",
                truncate_did(did.as_str())
            )));
        }

        // The retired legacy hex spellings — read by the vocabulary, refused
        // here (RFC-0874's amended Rule F3, RFC-0876 §Data Structures).
        if octo_ident::legacy_hex_did_to_key(did.as_str()).is_some() {
            return Err(ProtocolError::InvalidRecipient(format!(
                "envelope addressed to the named recipient {} in the retired legacy hex spelling, \
                 which this boundary refuses",
                truncate_did(did.as_str())
            )));
        }

        // The role gate (RFC-0876 Rule G5.18): the named form is request-only.
        if crate::payload_kind::is_response_kind(&envelope.payload_kind) {
            return Err(ProtocolError::InvalidRecipient(format!(
                "envelope addressed to the named recipient {} on a response payload kind: the \
                 named form is request-only, and a response is addressed to the requester's node id",
                truncate_did(expected_canonical_did.as_str())
            )));
        }

        // The raw-byte comparison. A signature-form slot is refused here, as
        // a mismatch: the two forms are syntactically identical, so the
        // receiver cannot name the form it was given (RFC-0873 Rule F8) and
        // the diagnostic names only the expected canonical DID.
        if did.as_str() == expected_canonical_did.as_str() {
            return Ok(());
        }
        Err(ProtocolError::InvalidRecipient(format!(
            "envelope addressed to the named recipient {}, not to this node's canonical DID {}",
            truncate_did(did.as_str()),
            truncate_did(expected_canonical_did.as_str())
        )))
    }
}

impl EnvelopeDispatcher for ReferenceDispatcher {
    fn dispatch(&self, envelope: &NodeEnvelope) -> Result<HandlerOutput, ProtocolError> {
        // The acceptance check set first (RFC-0875 Rule G5.9): no handler
        // sees an envelope that has not passed it.
        self.admit(envelope)?;

        // Dispatch payload to handler. Phase 1 ships a stub that
        // echoes the payload; concrete payload_kind-specific handlers land in
        // Phase 2 (wallet node mission `0871a`) and Phase 3 (specialized
        // node adoption missions `0870-b`, `0871b/c/d`).
        // Phase 2/3 nodes replace this echo with the handler's real output;
        // the shape is now the real one so that swap is a behaviour change
        // rather than a type change.
        Ok(HandlerOutput {
            response_payload: Some(envelope.payload.clone()),
            response_payload_kind: Some(envelope.payload_kind),
            note: None,
        })
    }
}

/// The maximum number of characters of an attacker-supplied DID that a
/// refusal diagnostic may echo (RFC-0876 §Error Handling).
///
/// The slot's contents are attacker-supplied, so the value seen is truncated
/// to a bounded prefix: an unbounded echo is a log-injection and
/// memory-growth surface.
const DIAGNOSTIC_DID_PREFIX_CHARS: usize = 24;

/// Truncate a DID to a bounded prefix, for a refusal diagnostic.
///
/// The result is at most `DIAGNOSTIC_DID_PREFIX_CHARS` characters plus the
/// ellipsis that marks the truncation.
fn truncate_did(did: &str) -> String {
    let mut out: String = did.chars().take(DIAGNOSTIC_DID_PREFIX_CHARS).collect();
    if did.chars().nth(DIAGNOSTIC_DID_PREFIX_CHARS).is_some() {
        out.push('…');
    }
    out
}

/// Convenience constructor for `ReferenceDispatcher` with a `ManualClock` and
/// permissive config. Public so integration tests in `tests/` can use it.
///
/// **The dispatcher stands in for the node whose id is `[0x01; 32]`** — the
/// test node id the substrate's own fixtures address. Under RFC-0875 Rule
/// G5.12 a dispatcher with no node id refuses every inbound envelope, so a
/// test dispatcher has to name the node it stands for.
///
/// Test-only helper (RFC-0875 §Implementation Phases, Phase 1).
#[deprecated(
    note = "test-only helper (RFC-0875 §Implementation Phases, Phase 1); install a DispatcherConfig carrying the node's own node id and served kinds"
)]
#[allow(deprecated)] // this helper is the one place `permissive()` is still the right shape.
pub fn test_dispatcher(now_unix_ms: u64) -> ReferenceDispatcher {
    test_dispatcher_for([0x01; 32], now_unix_ms)
}

/// Convenience constructor for `ReferenceDispatcher` with a `ManualClock` and a
/// permissive config, standing in for the node whose id is `node_id`.
///
/// Public so integration tests in `tests/` can use it.
///
/// Test-only helper (RFC-0875 §Implementation Phases, Phase 1).
#[deprecated(
    note = "test-only helper (RFC-0875 §Implementation Phases, Phase 1); install a DispatcherConfig carrying the node's own node id and served kinds"
)]
#[allow(deprecated)] // this helper is the one place `permissive()` is still the right shape.
pub fn test_dispatcher_for(node_id: [u8; 32], now_unix_ms: u64) -> ReferenceDispatcher {
    use octo_time::wall::ManualClock;
    ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(now_unix_ms)),
        DispatcherConfig::permissive().with_node_id(node_id),
    )
}

#[cfg(test)]
mod tests {
    // This module exercises the test-only helpers it is meant to pin.
    #![allow(deprecated)]

    use super::*;
    use crate::authorization::Ed25519SignatureBytes;
    use crate::payload_kind::{IDENTITY_RESOLVE, WALLET_MINT_CAPABILITY};
    use crate::recipient::RecipientRef;
    use ed25519_dalek::Signer;
    use ed25519_dalek::SigningKey;
    use octo_ident::CanonicalCodec;
    use octo_ident::DidCodec;
    use octo_time::wall::ManualClock;

    fn sample_did(seed: u8) -> octo_ident::WireDid {
        let mut pk = [0u8; 32];
        for (i, byte) in pk.iter_mut().enumerate() {
            *byte = seed.wrapping_add(i as u8);
        }
        let raw = CanonicalCodec::mint(&pk);
        CanonicalCodec::raw_to_wire(&raw).unwrap()
    }

    fn bs58_encode(input: &[u8]) -> String {
        const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let mut digits: Vec<u8> = vec![0];
        for byte in input {
            let mut carry = *byte as u32;
            for d in digits.iter_mut().rev() {
                carry += (*d as u32) * 256;
                *d = (carry % 58) as u8;
                carry /= 58;
            }
            while carry > 0 {
                digits.insert(0, (carry % 58) as u8);
                carry /= 58;
            }
        }
        let leading_zeros = input.iter().take_while(|&&b| b == 0).count();
        let mut s = String::new();
        s.push_str(&"1".repeat(leading_zeros));
        for d in &digits {
            s.push(ALPHABET[*d as usize] as char);
        }
        s
    }

    fn signed_envelope(
        from_seed: u8,
        payload_kind: PayloadKindId,
        nonce: [u8; 32],
        expires_at_unix_ms: u64,
    ) -> NodeEnvelope {
        signed_envelope_with_payload(
            from_seed,
            payload_kind,
            nonce,
            expires_at_unix_ms,
            vec![0x01, 0x02, 0x03],
        )
    }

    fn signed_envelope_with_payload(
        from_seed: u8,
        payload_kind: PayloadKindId,
        nonce: [u8; 32],
        expires_at_unix_ms: u64,
        payload: Vec<u8>,
    ) -> NodeEnvelope {
        let seed: [u8; 32] = {
            let mut k = [0u8; 32];
            for (i, byte) in k.iter_mut().enumerate() {
                *byte = from_seed.wrapping_add(i as u8);
            }
            k
        };
        let sk = SigningKey::from_bytes(&seed);
        // The DID carries the verifying key (public key), derived from the seed.
        let pk_bytes = sk.verifying_key().to_bytes();
        let wire_did_str = format!("did:octo:z{}", bs58_encode(&pk_bytes));
        let wire_did = octo_ident::WireDid::new(wire_did_str);
        let mut env = NodeEnvelope::build(
            wire_did.clone(),
            RecipientRef::Direct([0x01; 32]),
            payload_kind,
            payload.clone(),
            vec![],
            nonce,
            expires_at_unix_ms,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
        let sig = Ed25519SignatureBytes::from_signature(&sk.sign(preimage.as_ref()));
        env.authorization = vec![Authorization::Signature {
            signer_did: wire_did,
            sig,
        }];
        env
    }

    #[test]
    fn an_envelope_signed_by_a_key_the_sender_does_not_name_is_refused() {
        // Two unrelated keys. The envelope claims to come from A and is signed
        // by B. Before the RFC-0976 Rule G5/G6 check this verified: the
        // signature is good under B, and nothing compared B with `from_did`.
        let seed_of = |base: u8| {
            let mut k = [0u8; 32];
            for (i, byte) in k.iter_mut().enumerate() {
                *byte = base.wrapping_add(i as u8);
            }
            k
        };
        let sender_sk = SigningKey::from_bytes(&seed_of(7));
        let signer_sk = SigningKey::from_bytes(&seed_of(99));
        let sender_did = octo_ident::WireDid::new(format!(
            "did:octo:z{}",
            bs58_encode(&sender_sk.verifying_key().to_bytes())
        ));
        let signer_did = octo_ident::WireDid::new(format!(
            "did:octo:z{}",
            bs58_encode(&signer_sk.verifying_key().to_bytes())
        ));

        let payload = vec![0x01, 0x02, 0x03];
        let mut env = NodeEnvelope::build(
            sender_did.clone(),
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            payload.clone(),
            vec![],
            [0xff; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
        env.authorization = vec![Authorization::Signature {
            signer_did: signer_did.clone(),
            sig: Ed25519SignatureBytes::from_signature(&signer_sk.sign(preimage.as_ref())),
        }];

        let dispatcher = test_dispatcher(1_735_689_500_000);
        let err = dispatcher.verify_all(&env).unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SenderSignerMismatch { ref from_did, signer_did: ref s }
                    if *from_did == sender_did.as_str() && *s == signer_did.as_str()
            ),
            "expected a sender/signer mismatch, got {err:?}"
        );
    }

    #[test]
    fn a_canonical_from_did_naming_the_signing_key_is_accepted() {
        // RFC-0976 Rule G6: the comparison is by key, never by string. A
        // canonical `from_did` and a signature-form `signer_did` are two
        // spellings of one key, so string equality would refuse this and the
        // key comparison accepts it.
        let mut seed = [0u8; 32];
        for (i, byte) in seed.iter_mut().enumerate() {
            *byte = 21u8.wrapping_add(i as u8);
        }
        let sk = SigningKey::from_bytes(&seed);
        let pk = sk.verifying_key().to_bytes();
        let canonical = octo_ident::did_forms::canonical_did_from_key(&pk);
        let signature_form = octo_ident::WireDid::new(format!("did:octo:z{}", bs58_encode(&pk)));
        assert_ne!(canonical.as_str(), signature_form.as_str());

        let payload = vec![0x01, 0x02, 0x03];
        let mut env = NodeEnvelope::build(
            canonical,
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            payload.clone(),
            vec![],
            [0xfe; 32],
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
        env.authorization = vec![Authorization::Signature {
            signer_did: signature_form,
            sig: Ed25519SignatureBytes::from_signature(&sk.sign(preimage.as_ref())),
        }];

        let dispatcher = test_dispatcher(1_735_689_500_000);
        dispatcher
            .verify_all(&env)
            .expect("a canonical sender naming the signing key is admitted");
    }

    /// An in-memory `DidRegistry`, keyed the way the trait requires: by the
    /// canonical hash of the document's own key.
    #[derive(Default)]
    struct InMemoryRegistry {
        docs: std::sync::Mutex<std::collections::BTreeMap<[u8; 32], octo_ident::DidDocument>>,
    }

    impl InMemoryRegistry {
        fn insert(&self, public_key: &[u8; 32], doc: octo_ident::DidDocument) {
            self.docs.lock().unwrap().insert(
                octo_ident::registry::canonical_hash_for_key(public_key),
                doc,
            );
        }
    }

    impl octo_ident::DidRegistry for InMemoryRegistry {
        fn register(
            &self,
            public_key: &[u8; 32],
            doc: octo_ident::DidDocument,
            _authorization: Option<&octo_ident::DocumentWriteAuthorization>,
        ) -> Result<(), octo_ident::DidRegistryError> {
            self.docs.lock().unwrap().insert(
                octo_ident::registry::canonical_hash_for_key(public_key),
                doc,
            );
            Ok(())
        }

        fn resolve(
            &self,
            canonical_hash: &[u8; 32],
        ) -> Result<Option<octo_ident::DidDocument>, octo_ident::DidRegistryError> {
            Ok(self.docs.lock().unwrap().get(canonical_hash).cloned())
        }

        fn revoke(&self, _public_key: &[u8; 32]) -> Result<(), octo_ident::DidRegistryError> {
            Ok(())
        }

        fn list(&self) -> Result<Vec<octo_ident::DidDocument>, octo_ident::DidRegistryError> {
            Ok(Vec::new())
        }
    }

    fn seed_of(base: u8) -> [u8; 32] {
        let mut k = [0u8; 32];
        for (i, byte) in k.iter_mut().enumerate() {
            *byte = base.wrapping_add(i as u8);
        }
        k
    }

    /// An envelope from `identity_key` (named by its canonical DID) signed by
    /// `signer_key`, for the key-binding tests.
    fn envelope_signed_by(
        identity_key: &[u8; 32],
        signer_key: &[u8; 32],
        nonce: [u8; 32],
    ) -> NodeEnvelope {
        let signer_sk = SigningKey::from_bytes(signer_key);
        let from_did = octo_ident::did_forms::canonical_did_from_key(identity_key);
        let signer_did =
            octo_ident::did_forms::signature_did_from_key(&signer_sk.verifying_key().to_bytes());
        let payload = vec![0x01, 0x02, 0x03];
        let mut env = NodeEnvelope::build(
            from_did,
            RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            payload.clone(),
            vec![],
            nonce,
            1_735_689_600_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .unwrap();
        let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
        env.authorization = vec![Authorization::Signature {
            signer_did,
            sig: Ed25519SignatureBytes::from_signature(&signer_sk.sign(preimage.as_ref())),
        }];
        env
    }

    /// A document for `root_key` listing `methods` as verification methods.
    fn document_with_methods(
        root_key: [u8; 32],
        methods: Vec<octo_ident::rich_document::VerificationMethod>,
    ) -> octo_ident::DidDocument {
        octo_ident::DidDocument {
            public_key: root_key,
            verification_methods: methods,
            ..octo_ident::DidDocument::default()
        }
    }

    fn method_for(
        key: &[u8; 32],
        revoked_at: Option<u64>,
    ) -> octo_ident::rich_document::VerificationMethod {
        let mut method = octo_ident::rich_document::VerificationMethod::ed25519(
            octo_ident::signature_algorithm::VerificationMethodId::derive("operational-1"),
            *key,
            octo_ident::rich_document::CustodyPosture::Software,
        );
        method.revoked_at = revoked_at;
        method
    }

    fn dispatcher_with_registry(registry: InMemoryRegistry) -> ReferenceDispatcher {
        test_dispatcher(1_735_689_500_000).with_key_registry(std::sync::Arc::new(registry))
    }

    #[test]
    fn a_root_key_signing_an_envelope_is_refused_when_a_registry_is_wired() {
        // RFC-0979 R2. The root derives operational keys and signs rotation and
        // revocation linkage; signing envelopes with it is the exposure the
        // derivation exists to prevent.
        let root = seed_of(11);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let registry = InMemoryRegistry::default();
        registry.insert(&root_pk, document_with_methods(root_pk, vec![]));

        let env = envelope_signed_by(&root_pk, &root, [0xa1; 32]);
        let err = dispatcher_with_registry(registry)
            .verify_all(&env)
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SignerNotBound {
                    binding: crate::error::SignerBinding::RootKey,
                    ..
                }
            ),
            "expected a root-key refusal, got {err:?}"
        );
    }

    #[test]
    fn an_active_verification_method_may_sign_for_its_identity() {
        // The admission case RFC-0979 exists for: the envelope names the
        // identity, and an operational key published in its document signs.
        let root = seed_of(12);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let operational = seed_of(13);
        let operational_pk = SigningKey::from_bytes(&operational)
            .verifying_key()
            .to_bytes();
        let registry = InMemoryRegistry::default();
        registry.insert(
            &root_pk,
            document_with_methods(root_pk, vec![method_for(&operational_pk, None)]),
        );

        let env = envelope_signed_by(&root_pk, &operational, [0xa2; 32]);
        dispatcher_with_registry(registry)
            .verify_all(&env)
            .expect("an unrevoked verification method is admitted");
    }

    #[test]
    fn a_method_derived_for_another_purpose_is_refused_with_wrong_purpose() {
        // RFC-0983 §W8: an unrevoked verification method whose derivation
        // provenance names a purpose other than `envelope-sign` must not be
        // admitted as a signer — the cross-use RFC-0979 R4 exists to prevent.
        let root = seed_of(22);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let operational = seed_of(23);
        let operational_pk = SigningKey::from_bytes(&operational)
            .verifying_key()
            .to_bytes();
        let wrong_purpose_method = octo_ident::rich_document::VerificationMethod::derived(
            octo_ident::signature_algorithm::VerificationMethodId::derive("key-agreement-1"),
            octo_ident::signature_algorithm::AlgorithmId::derive("ed25519"),
            operational_pk.to_vec(),
            octo_ident::operational_key::OperationalPurpose::KeyAgreement,
            1,
            octo_ident::rich_document::CustodyPosture::Software,
        );
        let registry = InMemoryRegistry::default();
        registry.insert(
            &root_pk,
            document_with_methods(root_pk, vec![wrong_purpose_method]),
        );

        let env = envelope_signed_by(&root_pk, &operational, [0xa6; 32]);
        let err = dispatcher_with_registry(registry)
            .verify_all(&env)
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SignerNotBound {
                    binding: crate::error::SignerBinding::WrongPurpose,
                    ..
                }
            ),
            "expected a wrong-purpose refusal, got {err:?}"
        );
    }

    #[test]
    fn a_method_derived_for_envelope_sign_is_admitted() {
        // The positive half of §W8: a provenance-bearing method whose purpose
        // IS `envelope-sign` is admitted.
        let root = seed_of(24);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let operational = seed_of(25);
        let operational_pk = SigningKey::from_bytes(&operational)
            .verifying_key()
            .to_bytes();
        let right_purpose_method = octo_ident::rich_document::VerificationMethod::derived(
            octo_ident::signature_algorithm::VerificationMethodId::derive("envelope-sign-1"),
            octo_ident::signature_algorithm::AlgorithmId::derive("ed25519"),
            operational_pk.to_vec(),
            octo_ident::operational_key::OperationalPurpose::EnvelopeSign,
            1,
            octo_ident::rich_document::CustodyPosture::Software,
        );
        let registry = InMemoryRegistry::default();
        registry.insert(
            &root_pk,
            document_with_methods(root_pk, vec![right_purpose_method]),
        );

        let env = envelope_signed_by(&root_pk, &operational, [0xa7; 32]);
        dispatcher_with_registry(registry)
            .verify_all(&env)
            .expect("an envelope-sign derived method is admitted");
    }

    #[test]
    fn a_revoked_verification_method_is_refused() {
        let root = seed_of(14);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let operational = seed_of(15);
        let operational_pk = SigningKey::from_bytes(&operational)
            .verifying_key()
            .to_bytes();
        let registry = InMemoryRegistry::default();
        registry.insert(
            &root_pk,
            document_with_methods(
                root_pk,
                vec![method_for(&operational_pk, Some(1_700_000_000))],
            ),
        );

        let env = envelope_signed_by(&root_pk, &operational, [0xa3; 32]);
        let err = dispatcher_with_registry(registry)
            .verify_all(&env)
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SignerNotBound {
                    binding: crate::error::SignerBinding::RevokedMethod,
                    ..
                }
            ),
            "expected a revoked-method refusal, got {err:?}"
        );
    }

    #[test]
    fn a_key_the_document_does_not_list_is_refused() {
        let root = seed_of(16);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let stranger = seed_of(17);
        let registry = InMemoryRegistry::default();
        registry.insert(&root_pk, document_with_methods(root_pk, vec![]));

        let env = envelope_signed_by(&root_pk, &stranger, [0xa4; 32]);
        let err = dispatcher_with_registry(registry)
            .verify_all(&env)
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SignerNotBound {
                    binding: crate::error::SignerBinding::Unbound,
                    ..
                }
            ),
            "expected an unbound-key refusal, got {err:?}"
        );
    }

    #[test]
    fn an_identity_with_no_document_is_refused() {
        let root = seed_of(18);
        let root_pk = SigningKey::from_bytes(&root).verifying_key().to_bytes();
        let env = envelope_signed_by(&root_pk, &root, [0xa5; 32]);
        let err = dispatcher_with_registry(InMemoryRegistry::default())
            .verify_all(&env)
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProtocolError::SignerNotBound {
                    binding: crate::error::SignerBinding::UnknownIdentity,
                    ..
                }
            ),
            "expected an unknown-identity refusal, got {err:?}"
        );
    }

    #[test]
    fn dispatch_accepts_signed_envelope() {
        let env = signed_envelope(7, IDENTITY_RESOLVE, [0xff; 32], 1_735_689_600_000);
        let dispatcher = test_dispatcher(1_735_689_500_000);
        let out = dispatcher.dispatch(&env).unwrap();
        assert_eq!(out.response_payload, Some(vec![0x01, 0x02, 0x03]));
        // The echo reports the kind it is echoing, so a caller can route a
        // reply without sniffing the bytes.
        assert_eq!(out.response_payload_kind, Some(IDENTITY_RESOLVE));
    }

    #[test]
    fn dispatch_rejects_expired_envelope() {
        let env = signed_envelope(7, IDENTITY_RESOLVE, [0xff; 32], 1_000_000);
        let dispatcher = test_dispatcher(1_735_689_600_000);
        let err = dispatcher.dispatch(&env).unwrap_err();
        assert!(matches!(err, ProtocolError::Expired { .. }));
    }

    #[test]
    fn dispatch_rejects_replay() {
        let env = signed_envelope(7, IDENTITY_RESOLVE, [0xff; 32], 1_735_689_600_000);
        let dispatcher = test_dispatcher(1_735_689_500_000);
        dispatcher.dispatch(&env).unwrap();
        let err = dispatcher.dispatch(&env).unwrap_err();
        assert!(matches!(err, ProtocolError::ReplayDetected(_)));
    }

    #[test]
    fn dispatch_rejects_ttl_ceiling() {
        let env = signed_envelope(
            7,
            IDENTITY_RESOLVE,
            [0xff; 32],
            1_735_689_600_000 + 24 * 3600 * 1000, // +24h
        );
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_500_000)),
            DispatcherConfig {
                node_id: None,
                max_ttl_secs: 3600,
                served_kinds: vec![],
                authorization_signature_only_kinds: vec![],
                broadcast_admitted_kinds: Vec::new(),
                broadcast_admission_enabled: false,
            },
        );
        let err = dispatcher.dispatch(&env).unwrap_err();
        assert!(matches!(err, ProtocolError::TtlCeilingExceeded { .. }));
    }

    #[test]
    fn dispatch_rejects_unserved_payload_kind() {
        let env = signed_envelope(7, WALLET_MINT_CAPABILITY, [0xff; 32], 1_735_689_600_000);
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_500_000)),
            DispatcherConfig {
                node_id: None,
                max_ttl_secs: 3600,
                served_kinds: vec![IDENTITY_RESOLVE],
                authorization_signature_only_kinds: vec![],
                broadcast_admitted_kinds: Vec::new(),
                broadcast_admission_enabled: false,
            },
        );
        let err = dispatcher.dispatch(&env).unwrap_err();
        assert!(matches!(err, ProtocolError::UnknownPayloadKind(_)));
    }

    #[test]
    fn dispatch_rejects_nonce_reuse() {
        let dispatcher = test_dispatcher(1_735_689_500_000);
        // First envelope: consumes (envelope_id, nonce) for the sender.
        let env1 = signed_envelope(7, IDENTITY_RESOLVE, [0xff; 32], 1_735_689_600_000);
        dispatcher.dispatch(&env1).unwrap();
        // Second envelope: same sender + same nonce, but with a different
        // payload so the envelope_id changes (otherwise we'd hit ReplayDetected
        // first). The per-(sender, nonce) check must catch it as NonceReuse.
        let env2 = signed_envelope_with_payload(
            7,
            IDENTITY_RESOLVE,
            [0xff; 32],
            1_735_689_600_000,
            vec![0xff, 0xfe, 0xfd], // different from default [0x01, 0x02, 0x03]
        );
        let err = dispatcher.dispatch(&env2).unwrap_err();
        assert!(matches!(err, ProtocolError::NonceReuse { .. }));
    }

    #[test]
    fn dispatch_rejects_invalid_signature() {
        let env = signed_envelope(7, IDENTITY_RESOLVE, [0xff; 32], 1_735_689_600_000);
        let mut tampered = env.clone();
        // Swap the signature with one signed by a DIFFERENT key (seed 9).
        let other_pk_bytes: [u8; 32] = {
            let mut k = [0u8; 32];
            for (i, byte) in k.iter_mut().enumerate() {
                *byte = 9u8.wrapping_add(i as u8);
            }
            k
        };
        let other_sk = SigningKey::from_bytes(&other_pk_bytes);
        let preimage = signature_preimage(
            &tampered.envelope_id,
            tampered.from_did.as_str(),
            &tampered.payload,
        );
        let wrong_sig = Ed25519SignatureBytes::from_signature(&other_sk.sign(preimage.as_ref()));
        tampered.authorization = vec![Authorization::Signature {
            signer_did: sample_did(7),
            sig: wrong_sig,
        }];
        let dispatcher = test_dispatcher(1_735_689_500_000);
        let err = dispatcher.dispatch(&tampered).unwrap_err();
        assert!(matches!(err, ProtocolError::AuthorizationFailed(_)));
    }

    // Suppress unused warning when running `cargo test`.
    #[allow(dead_code)]
    fn _force_bs58_use() {
        let _ = bs58_encode(&[0u8; 32]);
    }

    // ── RFC-0872: the recipient check and the response-authorization rule ──

    fn signed_envelope_for(
        to: crate::recipient::RecipientRef,
        kind: crate::payload_kind::PayloadKindId,
        payload: Vec<u8>,
        signer_seed: u8,
    ) -> NodeEnvelope {
        let mut pk = [0u8; 32];
        for (i, byte) in pk.iter_mut().enumerate() {
            *byte = signer_seed.wrapping_add(i as u8);
        }
        let sk = SigningKey::from_bytes(&pk);
        let did = crate::node::signature_did_from_key(&sk.verifying_key().to_bytes());
        let mut env = NodeEnvelope::build(
            did.clone(),
            to,
            kind,
            payload,
            vec![],
            [0x11; 32],
            1_735_689_660_000,
            crate::envelope::VERSION_TAG_V2,
        )
        .expect("envelope");
        let preimage = signature_preimage(&env.envelope_id, did.as_str(), &env.payload);
        env.authorization = vec![crate::authorization::Authorization::Signature {
            signer_did: did,
            sig: crate::authorization::Ed25519SignatureBytes::from_signature(&sk.sign(&preimage)),
        }];
        env
    }

    #[test]
    fn an_envelope_addressed_to_another_node_is_rejected() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive().with_node_id([0x77; 32]),
        );
        let env = signed_envelope_for(
            crate::recipient::RecipientRef::Direct([0x01; 32]),
            IDENTITY_RESOLVE,
            vec![1, 2, 3],
            5,
        );
        let err = dispatcher.dispatch(&env).expect_err("wrong recipient");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    #[test]
    fn a_domain_addressed_envelope_is_rejected() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive().with_node_id([0x77; 32]),
        );
        let env = signed_envelope_for(
            crate::recipient::RecipientRef::Domain(sample_did(3)),
            IDENTITY_RESOLVE,
            vec![1, 2, 3],
            5,
        );
        let err = dispatcher.dispatch(&env).expect_err("domain recipient");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    #[test]
    fn an_envelope_addressed_to_this_node_is_accepted() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive().with_node_id([0x77; 32]),
        );
        let env = signed_envelope_for(
            crate::recipient::RecipientRef::Direct([0x77; 32]),
            IDENTITY_RESOLVE,
            vec![1, 2, 3],
            5,
        );
        dispatcher.dispatch(&env).expect("addressed to this node");
    }

    #[test]
    fn a_response_without_authorization_is_rejected() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive().with_node_id([0x77; 32]),
        );
        let mut env = signed_envelope_for(
            crate::recipient::RecipientRef::Direct([0x77; 32]),
            crate::payload_kind::IDENTITY_RESOLVE_RESPONSE,
            vec![1, 2, 3],
            5,
        );
        env.authorization.clear();
        let err = dispatcher.dispatch(&env).expect_err("unsigned response");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "got {err:?}"
        );
    }

    #[test]
    fn a_request_without_authorization_is_not_a_response_rule_failure() {
        // Rule G5.4 is scoped to responses: a request's authorization rules
        // are the sender's business.
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive().with_node_id([0x77; 32]),
        );
        let env = signed_envelope_for(
            crate::recipient::RecipientRef::Direct([0x77; 32]),
            IDENTITY_RESOLVE,
            vec![1, 2, 3],
            5,
        );
        dispatcher
            .dispatch(&env)
            .expect("request without the response rule");
    }
    // ── RFC-0982: broadcast admission, bounds and the discovery fence ──────

    fn broadcast_config(kind: PayloadKindId) -> DispatcherConfig {
        DispatcherConfig::permissive()
            .with_node_id([0x77; 32])
            .with_served_kinds(vec![kind])
            .with_broadcast_admitted_kinds(vec![kind])
            .with_broadcast_admission_enabled(true)
    }

    /// TV-0982-1: a receiver with an empty `served_kinds` does not admit a D1
    /// envelope (RFC-0982 Rule D1a).
    #[test]
    fn tv_0982_1_empty_served_kinds_refuses_broadcast() {
        let kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive()
                .with_node_id([0x77; 32])
                .with_broadcast_admitted_kinds(vec![kind])
                .with_broadcast_admission_enabled(true),
        );
        let env = signed_envelope_for(RecipientRef::Broadcast, kind, vec![1, 2, 3], 5);
        let err = dispatcher.dispatch(&env).expect_err("D1a refusal");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// TV-0982-2: a receiver with an unset `node_id` refuses a D1 envelope
    /// `InvalidRecipient` (RFC-0982 Rule D1b).
    #[test]
    fn tv_0982_2_unset_node_id_refuses_broadcast() {
        let kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive()
                .with_served_kinds(vec![kind])
                .with_broadcast_admitted_kinds(vec![kind])
                .with_broadcast_admission_enabled(true),
        );
        let env = signed_envelope_for(RecipientRef::Broadcast, kind, vec![1, 2, 3], 5);
        let err = dispatcher.dispatch(&env).expect_err("D1b refusal");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// TV-0982-3: a receiver with `broadcast_admission_enabled` unset refuses
    /// a D1 envelope (RFC-0982 Rule D1c).
    #[test]
    fn tv_0982_3_disabled_flag_refuses_broadcast() {
        let kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive()
                .with_node_id([0x77; 32])
                .with_served_kinds(vec![kind])
                .with_broadcast_admitted_kinds(vec![kind]),
        );
        let env = signed_envelope_for(RecipientRef::Broadcast, kind, vec![1, 2, 3], 5);
        let err = dispatcher.dispatch(&env).expect_err("D1c refusal");
        assert!(
            matches!(err, ProtocolError::InvalidRecipient(_)),
            "got {err:?}"
        );
    }

    /// TV-0982-4: a Broadcast frame of a kind the receiver serves and D2
    /// contains is admitted (RFC-0982 Rule D1).
    #[test]
    fn tv_0982_4_served_d2_kind_is_admitted_under_broadcast() {
        let kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            broadcast_config(kind),
        );
        let env = signed_envelope_for(RecipientRef::Broadcast, kind, vec![1, 2, 3], 5);
        dispatcher.dispatch(&env).expect("D1 admission");
    }

    /// TV-0982-5: a Broadcast frame of a kind the receiver does not serve is
    /// refused `UnknownPayloadKind` at check 5 (RFC-0982 Rule D1).
    #[test]
    fn tv_0982_5_unserved_broadcast_kind_is_refused_at_check_five() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive()
                .with_node_id([0x77; 32])
                .with_served_kinds(vec![IDENTITY_RESOLVE])
                .with_broadcast_admitted_kinds(vec![crate::payload_kind::QUOTA_FORWARD_REQUEST])
                .with_broadcast_admission_enabled(true),
        );
        let env = signed_envelope_for(
            RecipientRef::Broadcast,
            crate::payload_kind::QUOTA_FORWARD_REQUEST,
            vec![1, 2, 3],
            5,
        );
        let err = dispatcher.dispatch(&env).expect_err("check 5 refusal");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// TV-0982-6: a Broadcast D2 kind at the wallet node is refused
    /// `UnknownPayloadKind` at check 5, because the wallet does not serve it.
    #[test]
    fn tv_0982_6_wallet_refuses_broadcast_d2_kind_at_check_five() {
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            DispatcherConfig::permissive()
                .with_node_id([0x77; 32])
                .with_served_kinds(vec![WALLET_MINT_CAPABILITY])
                .with_broadcast_admitted_kinds(vec![WALLET_MINT_CAPABILITY])
                .with_broadcast_admission_enabled(true),
        );
        let env = signed_envelope_for(
            RecipientRef::Broadcast,
            crate::payload_kind::QUOTA_FORWARD_REQUEST,
            vec![1, 2, 3],
            5,
        );
        let err = dispatcher
            .dispatch(&env)
            .expect_err("wallet check 5 refusal");
        assert!(
            matches!(err, ProtocolError::UnknownPayloadKind(_)),
            "got {err:?}"
        );
    }

    /// RFC-0982 Rule D3: for an envelope admitted under D1, the authorization
    /// arm reads `broadcast_admitted_kinds` and not
    /// `authorization_signature_only_kinds`. A broadcast kind in the broadcast
    /// set with two signatures is refused even when the signature-only set
    /// does not list it.
    #[test]
    fn d3_broadcast_authorization_arm_reads_the_broadcast_set() {
        let kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let dispatcher = ReferenceDispatcher::new(
            ValidationCache::new(),
            Box::new(ManualClock::new(1_735_689_600_000)),
            broadcast_config(kind),
        );
        let mut env = signed_envelope_for(RecipientRef::Broadcast, kind, vec![1, 2, 3], 5);
        let second = env.authorization[0].clone();
        env.authorization.push(second);
        let err = dispatcher.dispatch(&env).expect_err("D3 refusal");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "got {err:?}"
        );
    }

    /// TV-0982-13: a discovery flood does not evict a general reservation,
    /// while a forward-request flood does evict general reservations — the
    /// fence covers the seven discovery kinds only (RFC-0982 Rule D9b).
    #[test]
    fn tv_0982_13_discovery_flood_does_not_evict_a_general_reservation() {
        let disc_kind = crate::payload_kind::QUOTA_ROUTER_ANNOUNCE;
        let gen_kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let mut cache = ValidationCache::new().with_discovery_kinds(vec![disc_kind]);

        let general = [0xAAu8; 32];
        cache.record_envelope_id(general, &gen_kind);

        for i in 0..=(MAX_SEEN_DISCOVERY_ENVELOPE_IDS as u64) {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&i.to_le_bytes());
            id[31] = 0xBB;
            cache.record_envelope_id(id, &disc_kind);
        }
        assert!(
            cache.has_envelope_id(&general, &gen_kind),
            "a discovery flood must not evict a general reservation"
        );

        for i in 0..=(MAX_SEEN_ENVELOPE_IDS as u64) {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&i.to_le_bytes());
            id[31] = 0xCC;
            cache.record_envelope_id(id, &gen_kind);
        }
        assert!(
            !cache.has_envelope_id(&general, &gen_kind),
            "a forward-request flood must evict the oldest general reservation"
        );
    }

    /// TV-0982-14: `has_envelope_id` returns true for an id present in either
    /// set, and `release_envelope_id` removes the id from both.
    #[test]
    fn tv_0982_14_lookup_consults_both_sets_and_release_removes_from_both() {
        let disc_kind = crate::payload_kind::QUOTA_ROUTER_ANNOUNCE;
        let gen_kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let mut cache = ValidationCache::new().with_discovery_kinds(vec![disc_kind]);

        let disc_id = [0x11u8; 32];
        let gen_id = [0x22u8; 32];
        cache.record_envelope_id(disc_id, &disc_kind);
        cache.record_envelope_id(gen_id, &gen_kind);

        // Lookup consults both sets regardless of the kind passed.
        assert!(cache.has_envelope_id(&disc_id, &gen_kind));
        assert!(cache.has_envelope_id(&gen_id, &disc_kind));

        // Release removes the id from both sets.
        cache.release_envelope_id(&disc_id, &gen_kind);
        assert!(!cache.has_envelope_id(&disc_id, &disc_kind));
        cache.release_envelope_id(&gen_id, &disc_kind);
        assert!(!cache.has_envelope_id(&gen_id, &gen_kind));
    }

    /// TV-0982-15: the reservation triple takes a kind, and the fence is
    /// populated and released — an in-crate `#[cfg(test)]` unit test because
    /// `release_envelope_id` is crate-private.
    #[test]
    fn tv_0982_15_fence_is_populated_by_kind_and_released() {
        let disc_kind = crate::payload_kind::QUOTA_ROUTER_ANNOUNCE;
        let gen_kind = crate::payload_kind::QUOTA_FORWARD_REQUEST;
        let mut cache = ValidationCache::new().with_discovery_kinds(vec![disc_kind]);

        let disc_id = [0x33u8; 32];
        let gen_id = [0x44u8; 32];
        cache.record_envelope_id(disc_id, &disc_kind);
        cache.record_envelope_id(gen_id, &gen_kind);

        assert!(cache.seen_discovery_envelope_ids.contains(&disc_id));
        assert!(!cache.seen_envelope_ids.contains(&disc_id));
        assert!(cache.seen_envelope_ids.contains(&gen_id));
        assert!(!cache.seen_discovery_envelope_ids.contains(&gen_id));

        cache.release_envelope_id(&disc_id, &disc_kind);
        cache.release_envelope_id(&gen_id, &gen_kind);
        assert!(cache.seen_discovery_envelope_ids.is_empty());
        assert!(cache.seen_envelope_ids.is_empty());
    }

    /// FW-0981-7: the per-sender nonce map is bounded and evicts oldest-first.
    #[test]
    fn fw_0981_7_seen_nonces_are_bounded() {
        let mut cache = ValidationCache::new();
        for i in 0..=(MAX_SEEN_NONCES as u64) {
            let mut nonce = [0u8; 32];
            nonce[..8].copy_from_slice(&i.to_le_bytes());
            cache.record_nonce("did:octo:zsender", nonce, u64::MAX);
        }
        assert_eq!(cache.seen_nonces.len(), MAX_SEEN_NONCES);
        let first = [0u8; 32];
        assert!(!cache.has_nonce("did:octo:zsender", &first));
    }
}
