//! ORR error types (RFC-0858 §2.4).
//!
//! The enum below is the RFC's own, lifted verbatim from §2.4: the same
//! twenty-three variants, in the same order, with the RFC's own doc comments.
//! A variant that the RFC gives a **reason name** to carries that name in
//! [`OrrError::reason_name`], and the eighteen names are the registry the
//! monitoring surface counts by. Six variants are **not** drops of an envelope
//! — they are source-side or transport-layer conditions — and they carry **no**
//! reason name, because nothing was dropped.

use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum OrrError {
    /// Raised by a relay when the envelope's hop indexing is invalid, in either of
    /// two ways: the **relay's own hop index** is not below the header's
    /// `hop_count` (then `index` is the relay's own hop index and `max` is
    /// `hop_count - 1`), or the **header's `hop_count`** is outside the
    /// permitted range 2 to 8 (then `index` is the header's `hop_count` and
    /// `max` is 8). The operator-visible reason name is `invalid_hop_index`
    /// (§Operational Requirements -> Monitoring).
    ///
    /// (Stated in v1.6.0: the second case was previously raised as
    /// `InvalidRouteCount`, which is a **source-side** variant, so the relay's
    /// hop-count bound violation had no relay-side variant and carried the
    /// reason name `malformed_envelope` — one name for two conditions, and a
    /// counter that could not tell a truncated envelope from an out-of-range
    /// hop count.)
    #[error("Invalid hop index: {index}, max {max}")]
    InvalidHopIndex { index: u16, max: u16 },
    /// Raised by a relay when the hop MAC does not verify (§3.2 step 10) — a
    /// tampered record, a substituted envelope, or a wrong session key. The
    /// operator-visible reason name is `mac_failure`
    /// (§Operational Requirements -> Monitoring).
    #[error("MAC verification failed at hop {hop_index}")]
    MacVerificationFailed { hop_index: u16 },
    /// Raised by a relay when the payload blob's AEAD does not open (§3.2 step
    /// 14) — the layer was tampered with, or the session key is wrong. The
    /// operator-visible reason name is `decryption_failure`
    /// (§Operational Requirements -> Monitoring).
    #[error("Decryption failed at hop {hop_index}")]
    DecryptionFailed { hop_index: u16 },
    /// `sequence` is the envelope's `freshness_witness` — the source's per-route
    /// message counter for this message (§2.7.1, §10.1). It is the value the
    /// relay's high-water mark is compared against, and it is NOT a transport
    /// sequence number (stated in v1.4.6). The operator-visible reason name is
    /// `replay` (§Operational Requirements -> Monitoring).
    #[error("Replay detected for route {route_id:?}, sequence {sequence}")]
    ReplayDetected { route_id: [u8; 32], sequence: u64 },
    /// The route's epoch has passed. A SOURCE-side and mission-side error only:
    /// the epoch is inside the route id preimage and the route id is a one-way
    /// digest, so no relay can recover the epoch (§2.1).
    #[error("Route {route_id:?} expired at epoch {epoch}")]
    RouteExpired { route_id: [u8; 32], epoch: u64 },
    /// A **source-side** check: the length of the hop list the source selected
    /// is not the `hop_count` it is about to place in the outer header, so the
    /// source refuses to construct (§2.1, §2.6). It is **not a drop** —
    /// nothing was emitted — and it carries **no reason name**
    /// (§Operational Requirements -> Monitoring).
    #[error("Invalid route count: expected {expected}, got {actual}")]
    InvalidRouteCount { expected: u16, actual: u16 },
    /// Raised by the **transport layer**, not by the relay's onion path (§5.3):
    /// a relay's onion path never exhausts a fallback list, because it never
    /// reads one. The variant is retained for the transport adapter's use. It is
    /// **not a drop** of an onion envelope, and it carries **no reason name**
    /// (§Operational Requirements -> Monitoring).
    #[error("Transport fallback exhausted at hop {hop_index}")]
    TransportFallbackExhausted { hop_index: u16 },
    /// Raised by the **source** when it cannot produce the cover traffic its
    /// configuration calls for (§6.2, §6.3). The cover traffic is the
    /// **source's** — this RFC has **no cover-relay role** — so nothing is
    /// emitted and nothing is dropped. It is **not** a drop, and it carries
    /// **no reason name** (§Operational Requirements -> Monitoring).
    /// (Stated in v1.59.0: the variant carried no doc comment at all, and
    /// the table in §Error Handling gave its actor as **relay**, which no party
    /// in this protocol raises.)
    #[error("Cover traffic generation failed: {reason}")]
    CoverTrafficGenerationFailed { reason: String },
    /// The envelope's domain is outside the mission's anonymity set (§7.2). It
    /// is **not reachable in this revision** — the envelope carries no domain
    /// identifier — and it carries **no reason name**
    /// (§Operational Requirements -> Monitoring).
    #[error("Domain isolation violation: source {source_domain:?}, target {target_domain:?}")]
    DomainIsolationViolation {
        source_domain: [u8; 32],
        target_domain: [u8; 32],
    },
    /// A key-lifetime invariant was violated: a session, MAC or destination key
    /// was used outside the scope it was derived for. The variant NAME is
    /// retained from v1.1.0 for wire and code compatibility, but this RFC
    /// provides **no forward secrecy** against a relay's key compromise
    /// (§3.3) — the name must not be read as a claim of forward secrecy. It
    /// guards key **scoping**, not key **erasure**.
    #[error("Forward secrecy violation: {detail}")]
    ForwardSecrecyViolation { detail: String },
    /// Added in v1.3.0: the envelope's protocol version is not one this peer
    /// implements. The operator-visible reason name is `unsupported_version`
    /// (§Operational Requirements -> Monitoring).
    #[error("Unsupported protocol version: {version:#06x}")]
    UnsupportedProtocolVersion { version: u16 },
    /// Added in v1.3.0: the source detected a repeated message id for a route and refused
    /// to emit (see §10 Replay Protection)
    ///
    /// (Corrected in v1.41.0: this doc comment named **one** condition, but **two**
    /// conditions raise this variant — a `message_id` that collides within the route, and a
    /// **counter rewind**, the source's counter store falling below its high-water mark
    /// (§10.1, A12). The operator-visible reason names are `message_id_collision`
    /// and `counter_rewind` (§Operational Requirements -> Monitoring), and the
    /// rewind is the **critical** one:
    /// an undetected rewind repeats a `message_id` and a `(key, nonce)` pair. An
    /// implementation that read only this doc comment would implement the collision check
    /// and not the rewind check.)
    #[error("Message id collision on route {route_id:?}")]
    MessageIdCollision {
        route_id: [u8; 32],
        message_id: [u8; 32],
    },

    /// Added in v1.4.7: the envelope exceeded the ceiling of the carrier it was
    /// received on (§2.7.7). The operator-visible reason name is `oversize`.
    #[error("Envelope oversize: {measured} bytes exceeds the ceiling of {ceiling}")]
    Oversize { measured: usize, ceiling: usize },
    /// Added in v1.4.7: the envelope was shorter than the floor for the read being
    /// attempted. The operator-visible reason name is `malformed_envelope`.
    /// (Corrected in v1.59.0: this cited §3.2 step 2 alone, while the reason
    /// name is raised at **step 14** as well — in both the relay-hop and the
    /// exit-hop plaintext floors — and at every entry of §3.2's minimum-lengths
    /// table, as the note under the §Error Handling table says.)
    #[error("Malformed envelope: expected at least {expected_min} bytes, got {actual}")]
    MalformedEnvelope { expected_min: usize, actual: usize },
    /// Added in v1.4.7: the relay's own hop leaf did not match the
    /// `layered_route_root` in the outer header (§2.6, §3.2 step 13). The
    /// operator-visible reason name is `commitment_failure`.
    #[error("Route commitment failure at hop {hop_index}")]
    CommitmentFailure { hop_index: u16 },
    /// Added in v1.4.7: the X25519 shared secret was all zero, which the protocol
    /// MUST reject (§3.3). The operator-visible reason name is
    /// `invalid_shared_secret`. **Three roles raise it**: the **source**,
    /// which MUST reject a degenerate agreement before it emits (§3.1 steps
    /// 1c and 2c); the **relay** (§3.2 step 7); and the **destination**
    /// (§3.2's destination procedure, `InvalidSharedSecret { hop_index:
    /// 0xFFFF }`). (Stated in v1.59.0.)
    #[error("Invalid shared secret at hop {hop_index}")]
    InvalidSharedSecret { hop_index: u16 },
    /// Added in v1.4.7: the destination's descriptor failed one of its checks
    /// (§3.2's destination steps 1 to 5). The operator-visible reason name is
    /// `descriptor_failure`.
    ///
    /// `check` is the **step number** of the destination check that failed:
    /// `1` = the descriptor's `route_id` or `message_id` does not equal the
    /// header's, `2` = the descriptor's `dest_ephemeral_public` does not equal
    /// the header's, `3` = the descriptor's `layered_route_root` does not equal
    /// the header's, `4` = the descriptor's `payload_length` is not the length
    /// of the remaining descriptor bytes, `5` = the descriptor's `payload_length`
    /// exceeds 65536 bytes. The values are fixed by this RFC (stated in
    /// v1.5.0; before that, `check` was unconstrained and a test could not
    /// assert which id a given failure produced).
    #[error("Destination descriptor check {check} failed")]
    DescriptorFailure { check: u8 },
    /// Added in v1.4.7: the relay's high-water mark store was lost, so the relay
    /// can no longer prove the lower bound for any route it knows (§10.2). This
    /// is a **security event for the relay**, not a performance one, and the
    /// relay MUST expose it as a distinct signal. The operator-visible reason
    /// name is `high_water_state_lost` (§Operational Requirements ->
    /// Monitoring).
    #[error("High-water state lost for {routes} route(s)")]
    HighWaterStateLost { routes: usize },
    /// Added in v1.12.0: the hop record carried in the cleartext names a
    /// `relay_gateway` that is **none** of the gateway ids this relay is
    /// configured to serve as (§3.2 step 5). The record is not addressed to this
    /// relay, so the envelope is not the relay's to open. The operator-visible
    /// reason name is `gateway_id_mismatch`.
    #[error("Gateway id mismatch at hop {hop_index}")]
    GatewayIdMismatch { hop_index: u16 },
    /// Added in v1.12.0: the **instruction block's** AEAD did not open (§3.2
    /// step 11) — the wrong key, the wrong nonce, a tampered ciphertext, or a
    /// wrong AAD. This is a **distinct** AEAD open from the payload blob's
    /// (§3.2 step 14), and it is distinguished by its AAD's purpose byte:
    /// `0x01` for the instruction block and `0x00` for the payload blob. The
    /// operator-visible reason name is `instruction_decryption_failure`.
    #[error("Instruction block decryption failed at hop {hop_index}")]
    InstructionDecryptionFailed { hop_index: u16 },
    /// Added in v1.12.0: the instruction block's 16 padding bytes or its 26
    /// reserved bytes were **not** zero (§3.2 step 11) — a protocol violation
    /// by the sender, not a cryptographic failure. The operator-visible reason
    /// name is `invalid_instruction_block`.
    #[error("Invalid instruction block at hop {hop_index}")]
    InvalidInstructionBlock { hop_index: u16 },
    /// Added in v1.12.0: the transport vector the relay just read from the
    /// instruction block does **not** hash to the `transport_vector_root` in its
    /// own hop record (§3.2 step 12). This is the relay's **own** record, so it
    /// is a different check from `CommitmentFailure`, which compares the relay's
    /// hop leaf against the **header's** `layered_route_root` (§3.2 step 13).
    /// The operator-visible reason name is `transport_vector_mismatch`.
    #[error("Transport vector mismatch at hop {hop_index}")]
    TransportVectorMismatch { hop_index: u16 },
    /// Added in v1.13.0: the **destination's** AEAD did not open — the
    /// destination layer's own open, whose AAD's purpose byte is `0x02` (§3.2's
    /// destination procedure). This is a **third** AEAD, distinct from the
    /// relay's payload blob (`0x00`) and the instruction block (`0x01`), and it
    /// is the only one of the three that a **destination** performs. The
    /// operator-visible reason name is `destination_decryption_failure`.
    #[error("Destination layer decryption failed for route {route_id:?}")]
    DestinationDecryptionFailed { route_id: [u8; 32] },
}

/// The operator-visible reason names (RFC-0858 §Operational Requirements ->
/// Monitoring). The registry is **normative**: eighteen names, bound to
/// seventeen of the twenty-three variants. `MessageIdCollision` carries two
/// names — `message_id_collision` and `counter_rewind` — because two different
/// source-side conditions raise it, and `counter_rewind` is the critical one.
pub const REASON_NAMES: [&str; 18] = [
    "unsupported_version",
    "oversize",
    "malformed_envelope",
    "invalid_hop_index",
    "replay",
    "invalid_shared_secret",
    "mac_failure",
    "commitment_failure",
    "decryption_failure",
    "descriptor_failure",
    "message_id_collision",
    "counter_rewind",
    "high_water_state_lost",
    "gateway_id_mismatch",
    "instruction_decryption_failure",
    "invalid_instruction_block",
    "transport_vector_mismatch",
    "destination_decryption_failure",
];

/// Which of the two source-side conditions raised
/// [`OrrError::MessageIdCollision`].
///
/// §2.4's variant carries **two** operator-visible reason names, and the
/// variant's own fields (`route_id` and `message_id`) do not say which
/// condition raised it. The RFC's registry binds the names to *conditions*,
/// and says "an implementation MUST expose every drop it counts under the
/// name this registry gives it" — so the condition travels **beside** the
/// variant, and this enum is that carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageIdCondition {
    /// The derived `message_id` collided within the route: the name is
    /// `message_id_collision`.
    Collision,
    /// The source's counter store was rewound below its high-water mark: the
    /// name is `counter_rewind`, and the RFC calls this the **critical** one,
    /// because an undetected rewind repeats a `message_id` and a
    /// `(key, nonce)` pair.
    CounterRewind,
}

impl MessageIdCondition {
    /// The operator-visible reason name for the condition.
    pub fn reason_name(self) -> &'static str {
        match self {
            MessageIdCondition::Collision => "message_id_collision",
            MessageIdCondition::CounterRewind => "counter_rewind",
        }
    }
}

impl OrrError {
    /// The operator-visible reason name for a [`OrrError::MessageIdCollision`]
    /// raised under `condition`.
    ///
    /// [`OrrError::reason_name`] gives the variant's **default** name,
    /// `message_id_collision`. A source that detected a counter rewind counts
    /// it under `counter_rewind` instead, and this is how it says so.
    pub fn message_id_reason_name(condition: MessageIdCondition) -> &'static str {
        condition.reason_name()
    }
}

impl OrrError {
    /// The operator-visible reason name for this condition, or `None` when the
    /// condition carries **no** reason name at all.
    ///
    /// This is the RFC's registry binding: **seventeen** of the registry's
    /// **eighteen** names are reachable through it — the eighteenth,
    /// `counter_rewind`, is bound to the same variant under a second
    /// condition and is reachable through
    /// [`OrrError::message_id_reason_name`]. The seventeen include
    /// `high_water_state_lost`, whose metric
    /// is the RFC's own `orr_high_water_state_lost_total` — a **security
    /// event, not a drop**: "no envelope was discarded, so it is counted on
    /// its own counter and **not** on `orr_drop_total`".
    ///
    /// A [`OrrError::MessageIdCollision`] is reported under
    /// `message_id_collision` here, which is the variant's default name. The
    /// variant's **other** name, `counter_rewind`, belongs to the source-side
    /// counter condition: use [`OrrError::message_id_reason_name`] to select
    /// between the two.
    pub fn reason_name(&self) -> Option<&'static str> {
        Some(match self {
            OrrError::InvalidHopIndex { .. } => "invalid_hop_index",
            OrrError::MacVerificationFailed { .. } => "mac_failure",
            OrrError::DecryptionFailed { .. } => "decryption_failure",
            OrrError::ReplayDetected { .. } => "replay",
            OrrError::UnsupportedProtocolVersion { .. } => "unsupported_version",
            OrrError::Oversize { .. } => "oversize",
            OrrError::MalformedEnvelope { .. } => "malformed_envelope",
            OrrError::CommitmentFailure { .. } => "commitment_failure",
            OrrError::InvalidSharedSecret { .. } => "invalid_shared_secret",
            OrrError::DescriptorFailure { .. } => "descriptor_failure",
            OrrError::MessageIdCollision { .. } => "message_id_collision",
            OrrError::HighWaterStateLost { .. } => "high_water_state_lost",
            OrrError::GatewayIdMismatch { .. } => "gateway_id_mismatch",
            OrrError::InstructionDecryptionFailed { .. } => "instruction_decryption_failure",
            OrrError::InvalidInstructionBlock { .. } => "invalid_instruction_block",
            OrrError::TransportVectorMismatch { .. } => "transport_vector_mismatch",
            OrrError::DestinationDecryptionFailed { .. } => "destination_decryption_failure",
            // Not drops: nothing was discarded.
            OrrError::RouteExpired { .. }
            | OrrError::InvalidRouteCount { .. }
            | OrrError::TransportFallbackExhausted { .. }
            | OrrError::CoverTrafficGenerationFailed { .. }
            | OrrError::DomainIsolationViolation { .. }
            | OrrError::ForwardSecrecyViolation { .. } => return None,
        })
    }

    /// The reason name of a **counter rewind**, which is the second condition
    /// behind [`OrrError::MessageIdCollision`] and the one an operator must be
    /// able to tell apart from a plain collision.
    pub const COUNTER_REWIND_REASON: &'static str = "counter_rewind";

    /// Whether this condition is counted on the RFC's `orr_drop_total`
    /// counter.
    ///
    /// The RFC's registry gives each name a **metric identifier**, and they
    /// are not all the same: seventeen of the eighteen names are counted on
    /// `orr_drop_total{reason="..."}`, while `high_water_state_lost` is
    /// counted on `orr_high_water_state_lost_total` — "this is **not a
    /// drop**: no envelope was discarded, so it is counted on its own counter
    /// and **not** on `orr_drop_total`".
    ///
    /// So a reason name and a drop are two different things, and this method
    /// is the second one.
    pub fn counts_on_drop_total(&self) -> bool {
        !matches!(
            self,
            OrrError::HighWaterStateLost { .. }
                | OrrError::RouteExpired { .. }
                | OrrError::InvalidRouteCount { .. }
                | OrrError::TransportFallbackExhausted { .. }
                | OrrError::CoverTrafficGenerationFailed { .. }
                | OrrError::DomainIsolationViolation { .. }
                | OrrError::ForwardSecrecyViolation { .. }
        )
    }
}
