//! Multi-Transport Path Construction and Route Rotation (RFC-0858 §5, §9),
//! and the carrier ceiling that bounds an onion's payload (§2.7.7).
//!
//! **What the diversity objective is.** §8's diversity objective **ranks**
//! candidate routes; nothing in this RFC **requires** diversity, and the
//! `censorship_score` it ranks on is **source-local** with no published
//! provenance (§5.2.1). The builder below implements that ranking; it does
//! not deliver a censorship-resistance property, and it does not claim one.
//!
//! **What is source-local on the transport vector.** RFC-0851 and RFC-0860
//! publish no source for `domain_id` or `censorship_score`, so both are
//! opaque source-local values (§5.2.1) that a source MUST hold stable for a
//! route's lifetime. The provenance is source-local, not the bytes: the
//! values travel encrypted in the hop's next-hop instruction block (§2.7.3),
//! where the hop checks them against the `transport_vector_root` in its own
//! hop record (§3.2 step 12). The `bandwidth_class` field comes from
//! RFC-0851 §6's `u16` `OverlayEndpoint.bandwidth_class`, which is a 0-to-255
//! quantity; [`transport_vector_from_overlay_endpoint`] rejects a value above
//! 255 rather than truncating it.
//!
//! **What rotation is.** §9 gives five rotation triggers and six
//! requirements. Rotation is **not** a traffic-analysis defence: the RFC does
//! not claim that rotating a route prevents long-term traffic analysis, and
//! this module does not claim it either. What rotation does is re-key the
//! route completely — a fresh `route_nonce`, a new `route_id`, a re-key of
//! every derived value, a counter restart at 0, a recomputed route commitment
//! and the invalidation of the old route's derived keys.
//!
//! **The carrier ceiling.** An onion is carried inside a DOT envelope, so the
//! carrier's ceiling bounds the payload the source may put in it:
//!
//! ```text
//! DOT_OVERHEAD      = 282 bytes
//! ONION_OVERHEAD(H) = 320 + 542 * H                              -- everything but the payload
//!
//! MAX_PLAINTEXT(route) = min over the route's hops i of
//!                        ( carrier_max_payload(i) - DOT_OVERHEAD - ONION_OVERHEAD(H) )
//! ```
//!
//! The per-hop term is **542**, not the 370 this module carried before F19. F19
//! (§Per-Hop Outer Headers) makes each relay hop's inner plaintext additionally
//! carry the **next hop's** 172-byte outer header, and the exit's carry the
//! destination's, so an `H`-hop route carries `H` more headers than the pre-F19
//! shape. `onion_overhead` below derives both terms from the byte constants in
//! [`super::types`] rather than restating them, so the two cannot drift apart
//! again — which is exactly what happened: [`super::types::max_envelope_len`]
//! was updated for F19 and this function was not, so route selection admitted
//! carriers whose real envelope exceeds their ceiling.
//!
//! Five carriers are **always excluded** from onion routes, because their
//! ceilings are below the threshold at every permitted hop count: Twitter,
//! Bluesky, BLE, LoRa and IRC. Four impose **no** bound at all and are
//! omitted from the `min`: Webhook, NativeP2P, QUIC and TCP.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::dot::domain::PlatformType;
use crate::dot::envelope::ENVELOPE_WIRE_LEN;
use crate::gdp::OverlayEndpoint;

use super::types::{
    TransportVector, MAX_HOP_COUNT, MIN_HOP_COUNT, ONION_FIXED_OVERHEAD, ONION_PER_HOP_OVERHEAD,
};

/// An `OverlayEndpoint` that cannot be read into a transport vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportVectorError {
    /// `bandwidth_class` is above 255, the largest value RFC-0851 §6 permits.
    ///
    /// A source MUST reject the endpoint rather than truncating the value,
    /// because truncating would compute a `transport_vector_root` that no
    /// longer matches the directory's advertisement.
    BandwidthClassOutOfRange {
        /// The offending value.
        bandwidth_class: u16,
    },
}

impl std::fmt::Display for TransportVectorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportVectorError::BandwidthClassOutOfRange { bandwidth_class } => write!(
                f,
                "bandwidth_class {bandwidth_class} is outside the range 0 to 255"
            ),
        }
    }
}

impl std::error::Error for TransportVectorError {}

/// Build a source-local [`TransportVector`] from an RFC-0851 `OverlayEndpoint`.
///
/// `transport_type` and `priority` are taken from the endpoint as-is, and
/// `bandwidth_class` is taken from RFC-0851 §6's `u16` field. RFC-0851 §6
/// defines that field as a value in the range 0 to 255 inclusive and requires
/// a reader to **reject, not truncate**, an advertisement above 255, so a
/// `bandwidth_class` above 255 returns
/// [`TransportVectorError::BandwidthClassOutOfRange`] instead of being
/// truncated to `u8`.
///
/// `domain_id` and `censorship_score` are **caller-supplied source-local
/// values**, not fields of the endpoint: RFC-0851 and RFC-0860 publish no
/// source for either (§5.2.1). The caller MUST hold both stable for the
/// route's lifetime.
pub fn transport_vector_from_overlay_endpoint(
    endpoint: &OverlayEndpoint,
    domain_id: [u8; 32],
    censorship_score: u8,
) -> Result<TransportVector, TransportVectorError> {
    let bandwidth_class = u8::try_from(endpoint.bandwidth_class).map_err(|_| {
        TransportVectorError::BandwidthClassOutOfRange {
            bandwidth_class: endpoint.bandwidth_class,
        }
    })?;
    Ok(TransportVector {
        transport_type: endpoint.transport_type,
        domain_id,
        priority: endpoint.priority,
        bandwidth_class,
        censorship_score,
    })
}

/// The DOT envelope's overhead in bytes: the serialised RFC-0850
/// `DeterministicEnvelope` without its payload.
///
/// This is [`ENVELOPE_WIRE_LEN`] by reference, not a restatement of its value.
/// The module comment above records that restating a constant here once caused
/// route selection to admit carriers whose real envelope exceeds their ceiling,
/// and `onion_overhead` was fixed to derive its terms rather than restate them.
/// The same reasoning applies to this constant, and it is not hypothetical:
/// the wire length is a Layer-A value that a post-quantum migration changes
/// with the signature size. Restating it would leave route selection silently
/// computing against the superseded length. Do not restore the literal.
pub const DOT_OVERHEAD: usize = ENVELOPE_WIRE_LEN;

/// The onion's overhead in bytes, for a route of `hop_count` hops: everything
/// except the payload.
///
/// Both terms come from [`super::types`] rather than being restated here. They
/// were restated once, and the two copies drifted: this function kept the
/// pre-F19 `370` per-hop term after [`super::types::max_envelope_len`] had
/// moved to `542`, so route selection admitted carriers whose real envelope
/// exceeds their ceiling.
pub const fn onion_overhead(hop_count: u16) -> usize {
    ONION_FIXED_OVERHEAD + ONION_PER_HOP_OVERHEAD * hop_count as usize
}

/// The largest finite byte ceiling among the carriers: Matrix's 65536.
pub const MAX_FINITE_CEILING: usize = 65536;

/// A carrier's byte ceiling, or `None` when it imposes no bound.
///
/// The character-valued ceilings of QQ, WeChat, Reddit, DingTalk and Lark are
/// **not** byte ceilings: they bound a message's characters, not its bytes,
/// and they are not part of the `min`. A source MUST separately check a
/// message's size against such a carrier.
pub fn carrier_max_payload(platform: PlatformType) -> Option<usize> {
    Some(match platform {
        PlatformType::Telegram => 4096,
        PlatformType::Discord => 2000,
        PlatformType::Matrix => 65536,
        PlatformType::Nostr => 65536,
        PlatformType::Signal => 65536,
        PlatformType::Slack => 40000,
        PlatformType::WhatsApp => 65536,
        PlatformType::WebRTC => 65536,
        PlatformType::Udp => 65535,
        PlatformType::IRC => 512,
        PlatformType::LoRa => 256,
        PlatformType::Bluetooth => 244,
        // The RFC gives these two as approximate figures, and both are far
        // below the threshold at every permitted hop count, so the
        // approximation changes no outcome.
        PlatformType::Bluesky => 221,
        PlatformType::Twitter => 206,
        // No finite ceiling.
        PlatformType::Webhook
        | PlatformType::NativeP2P
        | PlatformType::Quic
        | PlatformType::Tcp => return None,
        // Character-valued ceilings, not byte ceilings.
        PlatformType::Reddit
        | PlatformType::WeChat
        | PlatformType::DingTalk
        | PlatformType::Lark
        | PlatformType::QQ => return None,
    })
}

/// The carriers that are excluded from onion routes at every permitted hop
/// count, because their ceiling is below `DOT_OVERHEAD + ONION_OVERHEAD(H)`.
pub fn is_always_excluded(platform: PlatformType) -> bool {
    matches!(
        platform,
        PlatformType::Twitter
            | PlatformType::Bluesky
            | PlatformType::Bluetooth
            | PlatformType::LoRa
            | PlatformType::IRC
    )
}

/// Whether the carrier is excluded from an onion route of `hop_count` hops.
///
/// §2.7.7's rule, with the threshold that depends on the route's own hop
/// count: "a carrier whose ceiling is ≤ `DOT_OVERHEAD +
/// ONION_OVERHEAD(H) = 282 + (320 + 542 * H)` bytes cannot carry an `H`-hop
/// onion **with any payload**, and such a transport **MUST be excluded from
/// onion routes by route selection".
///
/// A carrier with **no finite byte ceiling** imposes no bound and is never
/// excluded by this rule. The character-valued ceilings of QQ, WeChat,
/// Reddit, DingTalk and Lark bound characters rather than bytes, so they are
/// not excluded by this rule either — §2.7.7 requires a source to check
/// a message's size against such a carrier separately.
pub fn is_excluded_at(platform: PlatformType, hop_count: u16) -> bool {
    match carrier_max_payload(platform) {
        Some(ceiling) => {
            let threshold = DOT_OVERHEAD as i64 + onion_overhead(hop_count) as i64;
            ceiling as i64 <= threshold
        }
        None => false,
    }
}

/// The maximum payload a route of `hop_count` hops over the given carriers
/// can carry.
///
/// The result may be **negative**, which makes the route inadmissible, and a
/// result of exactly zero is also inadmissible: a route is admissible only
/// when `MAX_PLAINTEXT >= 1`.
pub fn max_plaintext(carriers: &[PlatformType], hop_count: u16) -> i64 {
    let overhead = DOT_OVERHEAD as i64 + onion_overhead(hop_count) as i64;
    let mut bound: Option<i64> = None;
    for platform in carriers {
        let Some(ceiling) = carrier_max_payload(*platform) else {
            // A carrier with no finite ceiling imposes no bound.
            continue;
        };
        let candidate = ceiling as i64 - overhead;
        bound = Some(match bound {
            Some(current) => current.min(candidate),
            None => candidate,
        });
    }
    match bound {
        // If every hop is unbounded, the source's own payload limit governs
        // — and that limit is the protocol maximum of §3.4, **65536 bytes**.
        //
        // It is **not** `MAX_FINITE_CEILING - overhead`: that figure is the
        // largest value a *finite* carrier (Matrix) permits, and it already
        // has the overhead subtracted from it. Subtracting the overhead a
        // second time understates the bound by the overhead, and §3.4's
        // 70192-byte envelope — the arithmetic maximum at the maximum route
        // — then comes out unconstructible, which §3.4 says it is not: "the
        // 70192-byte envelope is constructible after all" on a route whose
        // hops are all unbounded.
        None => crate::orr::types::MAX_PAYLOAD as i64,
        Some(value) => value,
    }
}

/// Whether a route over the given carriers is admissible for a payload of
/// `payload_len` bytes.
///
/// A route is admissible only when **both** hold:
///
/// - its hop count is in the protocol's range of 2 to 8 (§3.4: "A route
///   with `hop_count < 2` MUST be rejected at construction and MUST be
///   dropped at the relays, and a route with `hop_count > 8` MUST be
///   rejected at construction"), and
/// - its `MAX_PLAINTEXT` is at least 1, which is the same §2.7.7 rule the
///   carrier exclusion implements ("the route is admissible only when
///   `MAX_PLAINTEXT(route) ≥ 1`").
pub fn route_admits(carriers: &[PlatformType], hop_count: u16, payload_len: usize) -> bool {
    if !(MIN_HOP_COUNT..=MAX_HOP_COUNT).contains(&hop_count) {
        return false;
    }
    let bound = max_plaintext(carriers, hop_count);
    bound >= 1 && payload_len as i64 <= bound
}

// -- Multi-Transport Path Construction --

/// Carrier selection strategy for multi-transport paths.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum CarrierSelectionStrategy {
    /// Maximize transport diversity across hops
    MaxDiversity = 0x0001,
    /// Prefer highest censorship resistance score
    CensorshipResistance = 0x0002,
    /// Prefer highest bandwidth
    Bandwidth = 0x0003,
    /// Balanced: weighted sum of diversity, censorship, bandwidth
    Balanced = 0x0004,
}

/// Multi-transport path builder.
///
/// Constructs onion paths where each hop uses a different carrier.
///
/// **What this builder does and does not claim.** It **ranks** candidate
/// carriers by the strategy given, and it **excludes** the carriers that
/// §2.7.7 excludes. It does **not** deliver censorship resistance or
/// traffic-analysis resistance, and it does not claim them: §8's diversity
/// objective is a **target, not a constraint**, the `censorship_score` it
/// ranks on is **source-local** with no published provenance (§5.2.1), and
/// nothing here makes the route unobservable.
pub struct MultiTransportPathBuilder {
    /// Available carriers per hop position
    available: Vec<Vec<TransportVector>>,
    /// Selection strategy
    strategy: CarrierSelectionStrategy,
}

impl MultiTransportPathBuilder {
    /// Create a new path builder.
    pub fn new(strategy: CarrierSelectionStrategy) -> Self {
        Self {
            available: Vec::new(),
            strategy,
        }
    }

    /// Add available carriers for a hop position.
    pub fn add_hop_carriers(&mut self, carriers: Vec<TransportVector>) {
        self.available.push(carriers);
    }

    /// Build the path by selecting one carrier per hop.
    ///
    /// Each hop picks a different `transport_type` when the strategy is
    /// diversity, and the carriers §2.7.7 excludes are never picked.
    ///
    /// A hop with **no** admissible carrier contributes nothing, so the
    /// returned path can be **shorter** than the hop count that was added.
    /// The caller checks the result's length against the hop count it
    /// intended: a path shorter than the route's hop count is not a route.
    pub fn build(&self) -> Vec<TransportVector> {
        let mut selected = Vec::with_capacity(self.available.len());
        let mut used_types: BTreeSet<u16> = BTreeSet::new();
        // The route being built has one hop per added hop position, so the
        // exclusion threshold is the one for that hop count.
        let hop_count = u16::try_from(self.available.len()).unwrap_or(u16::MAX);

        for carriers in &self.available {
            let Some(best) = self.select_best_carrier(carriers, &used_types, hop_count) else {
                continue;
            };
            used_types.insert(best.transport_type);
            selected.push(best);
        }

        selected
    }

    /// Select the best carrier from available options, preferring unused types.
    ///
    /// The carriers §2.7.7 excludes are removed **before** the ranking, not
    /// after it: "a carrier whose ceiling is ≤ `DOT_OVERHEAD +
    /// ONION_OVERHEAD(H)` cannot carry an `H`-hop onion with any payload and
    /// **MUST be excluded** from onion routes by route selection". The
    /// threshold is the one for **the route being built**, so it is applied
    /// with this path's own hop count.
    ///
    /// `None` means the hop has **no** admissible carrier.
    fn select_best_carrier(
        &self,
        carriers: &[TransportVector],
        used_types: &BTreeSet<u16>,
        hop_count: u16,
    ) -> Option<TransportVector> {
        let admissible: Vec<&TransportVector> = carriers
            .iter()
            .filter(
                |carrier| match PlatformType::from_u16(carrier.transport_type) {
                    Some(platform) => !is_excluded_at(platform, hop_count),
                    // A transport type this build does not know is not on the
                    // RFC-0850 exclusion list, so it is not excluded here.
                    None => true,
                },
            )
            .collect();

        let best = match self.strategy {
            CarrierSelectionStrategy::MaxDiversity => {
                // Prefer carrier with unused transport_type, highest censorship_score
                admissible.iter().copied().max_by(|a, b| {
                    let a_new = !used_types.contains(&a.transport_type) as u8;
                    let b_new = !used_types.contains(&b.transport_type) as u8;
                    a_new
                        .cmp(&b_new)
                        .then(a.censorship_score.cmp(&b.censorship_score))
                })
            }
            CarrierSelectionStrategy::CensorshipResistance => admissible
                .iter()
                .copied()
                .max_by_key(|c| c.censorship_score),
            CarrierSelectionStrategy::Bandwidth => {
                admissible.iter().copied().max_by_key(|c| c.bandwidth_class)
            }
            CarrierSelectionStrategy::Balanced => admissible.iter().copied().max_by_key(|c| {
                let diversity_bonus = if !used_types.contains(&c.transport_type) {
                    100u16
                } else {
                    0
                };
                diversity_bonus + c.censorship_score as u16 + c.bandwidth_class as u16
            }),
        };
        best.cloned()
    }

    /// Compute transport diversity score for a path.
    ///
    /// Returns the number of distinct transport types used.
    pub fn compute_diversity(path: &[TransportVector]) -> usize {
        path.iter()
            .map(|v| v.transport_type)
            .collect::<BTreeSet<_>>()
            .len()
    }
}

// -- Route Rotation (RFC-0858 §9) --

/// Route rotation trigger types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum RotationTrigger {
    /// Time-based: rotate after N epochs
    TimeBased = 0x0001,
    /// Suspicion-based: rotate when anomaly detected
    SuspicionBased = 0x0002,
    /// Manual: rotate on explicit request
    Manual = 0x0003,
}

/// Route rotation configuration.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RotationConfig {
    /// Rotation interval in logical time units
    pub interval: u64,
    /// Trigger type
    pub trigger: RotationTrigger,
    /// Whether to use dual-route handshake (seamless rotation)
    pub seamless: bool,
    /// Grace period for old route after rotation (time units)
    pub grace_period: u64,
}

impl Default for RotationConfig {
    fn default() -> Self {
        Self {
            interval: 300,
            trigger: RotationTrigger::TimeBased,
            seamless: true,
            grace_period: 30,
        }
    }
}

/// Route rotator — manages automatic route rotation.
///
/// RFC-0858 §9: onion routes **SHOULD** rotate periodically, and the five
/// triggers are the elapsed-epoch threshold, trust degradation, censorship
/// detection, compromise suspicion and a mission policy change. What rotation
/// **must** do is re-key the route completely: a fresh `route_nonce`, a new
/// `route_id`, a re-key of every derived value, a counter restart at 0, a
/// recomputed route commitment and the invalidation of the old route's
/// derived keys.
///
/// This type tracks the **lifecycle** of that rotation — when it is due, which
/// route is live, and whether a successor is being established before the old
/// route is retired. It does not itself draw the new nonce, derive the new
/// route id or recompute the commitment: those are the source's construction
/// steps (§2.1, §2.6), and a caller that reuses a derived value across a
/// rotation has committed the nonce-reuse defect §9 names.
///
/// The seamless mode establishes the successor while the old route is still
/// live; the non-seamless mode switches immediately.
pub struct RouteRotator {
    /// Current active route ID
    pub current_route: Option<[u8; 32]>,
    /// Next route being established (for seamless rotation)
    pub next_route: Option<[u8; 32]>,
    /// Epoch when current route was activated
    pub current_epoch: u64,
    /// Rotation configuration
    pub config: RotationConfig,
    /// Whether rotation is in progress
    pub rotation_in_progress: bool,
    /// Whether a suspicion-based rotation has been triggered (§9's
    /// "relay compromise suspicion" trigger).
    ///
    /// The suspicion is observed outside this crate, so the trigger is a flag
    /// the caller sets with [`RouteRotator::trigger_rotation`].
    pub suspicion_triggered: bool,
}

impl RouteRotator {
    /// Create a new route rotator.
    pub fn new(config: RotationConfig) -> Self {
        Self {
            current_route: None,
            next_route: None,
            current_epoch: 0,
            config,
            rotation_in_progress: false,
            suspicion_triggered: false,
        }
    }

    /// Set the initial route.
    pub fn set_route(&mut self, route_id: [u8; 32], epoch: u64) {
        self.current_route = Some(route_id);
        self.current_epoch = epoch;
    }

    /// Check if rotation is needed.
    pub fn should_rotate(&self, current_epoch: u64) -> bool {
        if self.current_route.is_none() {
            return false;
        }
        match self.config.trigger {
            RotationTrigger::TimeBased => {
                current_epoch.saturating_sub(self.current_epoch) >= self.config.interval
            }
            RotationTrigger::SuspicionBased => self.suspicion_triggered,
            RotationTrigger::Manual => false,
        }
    }

    /// Start seamless rotation: establish new route while old is still active.
    ///
    /// Returns true if rotation started successfully.
    ///
    /// The new route id **must differ** from the current one. §9 item 2: "A
    /// new `route_id`. The route id is derived from the preimage of §2.1, so
    /// a fresh `route_nonce` yields a fresh route id. **The new route id MUST
    /// differ from the old one**; a source that cannot guarantee that MUST NOT
    /// rotate onto the old route id." Rotating onto the old id would restart
    /// the counter on an unchanged route id, which §9 item 4 calls safe
    /// "**only** because the route id is new" — so it would repeat every
    /// `message_id` on the route.
    pub fn start_rotation(&mut self, new_route_id: [u8; 32]) -> bool {
        if self.rotation_in_progress {
            return false; // already rotating
        }
        if self.current_route == Some(new_route_id) {
            // The new route id must differ from the old one (§9 item 2).
            return false;
        }
        if self.next_route == Some(new_route_id) {
            return false;
        }
        self.suspicion_triggered = false;
        if self.config.seamless {
            self.next_route = Some(new_route_id);
            self.rotation_in_progress = true;
            true
        } else {
            // Non-seamless: immediate switch
            self.current_route = Some(new_route_id);
            self.rotation_in_progress = false;
            true
        }
    }

    /// Complete the rotation: promote next route to current.
    pub fn complete_rotation(&mut self, epoch: u64) -> bool {
        if !self.rotation_in_progress || self.next_route.is_none() {
            return false;
        }
        self.current_route = self.next_route.take();
        self.current_epoch = epoch;
        self.rotation_in_progress = false;
        true
    }

    /// Whether a suspicion-based rotation has been triggered.
    ///
    /// §9 lists "Relay compromise suspicion" among the five rotation
    /// triggers. The suspicion itself is **outside** this crate: it is
    /// something the node observes about a relay, and this type does not
    /// observe anything. So the trigger is a **flag** the caller sets, and
    /// [`RouteRotator::should_rotate`] then reports the rotation as due.
    ///
    /// The flag is cleared by [`RouteRotator::start_rotation`], which is what
    /// starts the rotation.
    pub fn trigger_rotation(&mut self) {
        if self.config.trigger == RotationTrigger::SuspicionBased {
            self.suspicion_triggered = true;
        }
    }

    /// Check if the old route is still in grace period.
    pub fn is_in_grace_period(&self, current_epoch: u64, old_route_epoch: u64) -> bool {
        current_epoch.saturating_sub(old_route_epoch) < self.config.grace_period
    }
}

// -- Identity Preservation --

/// Verify that a peer identity is preserved across route changes.
///
/// RFC-0858 §9 does **not** state this requirement: the RFC's §9 lists the
/// rotation triggers and the six things a rotation must do, and a peer id is
/// none of them. What the RFC does require is that a rotation re-key the route
/// completely (§9 item 3), and a peer id is not a derived value of the route.
///
/// This helper is therefore a **source-local** check on the caller's own
/// identity handling, not a protocol requirement. It asserts that the two
/// ids are the same; it does not, and cannot, establish that the ORR preserved
/// the identity.
pub fn verify_identity_preservation(old_peer_id: &[u8; 32], new_peer_id: &[u8; 32]) -> bool {
    old_peer_id == new_peer_id
}

/// Compute a diversity score for a set of transport vectors.
///
/// Higher score = more diverse transport types.
/// Score = number of distinct transport types / total hops * 100
pub fn compute_transport_diversity_score(vectors: &[TransportVector]) -> u8 {
    if vectors.is_empty() {
        return 0;
    }
    let distinct = vectors
        .iter()
        .map(|v| v.transport_type)
        .collect::<BTreeSet<_>>()
        .len();
    ((distinct * 100) / vectors.len()).min(100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_vector(transport_type: u16, censorship: u8, bandwidth: u8) -> TransportVector {
        TransportVector {
            transport_type,
            domain_id: [0xAA; 32],
            priority: 10,
            bandwidth_class: bandwidth,
            censorship_score: censorship,
        }
    }

    fn make_endpoint(bandwidth_class: u16) -> OverlayEndpoint {
        OverlayEndpoint {
            transport_type: 0x0001,
            endpoint_hash: [0xBB; 32],
            priority: 7,
            bandwidth_class,
            flags: 0,
        }
    }

    #[test]
    fn the_overlay_endpoint_conversion_copies_its_fields_and_source_local_values() {
        let vector =
            transport_vector_from_overlay_endpoint(&make_endpoint(255), [0xCC; 32], 42).unwrap();
        assert_eq!(vector.transport_type, 0x0001);
        assert_eq!(vector.priority, 7);
        assert_eq!(vector.bandwidth_class, 255);
        assert_eq!(vector.domain_id, [0xCC; 32]);
        assert_eq!(vector.censorship_score, 42);
    }

    #[test]
    fn a_bandwidth_class_above_255_is_rejected_not_truncated() {
        for too_high in [256u16, 65_535] {
            assert_eq!(
                transport_vector_from_overlay_endpoint(&make_endpoint(too_high), [0; 32], 0),
                Err(TransportVectorError::BandwidthClassOutOfRange {
                    bandwidth_class: too_high,
                })
            );
        }
    }

    // -- MultiTransportPathBuilder tests --

    #[test]
    fn test_path_builder_max_diversity() {
        let mut builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::MaxDiversity);
        builder.add_hop_carriers(vec![make_vector(1, 200, 50), make_vector(2, 150, 80)]);
        builder.add_hop_carriers(vec![make_vector(1, 100, 90), make_vector(3, 180, 60)]);
        let path = builder.build();
        assert_eq!(path.len(), 2);
        // Hop 0: both unused, picks type 1 (higher censorship 200 > 150)
        // Hop 1: type 1 used, picks type 3 (unused, censorship 180)
        assert_ne!(path[0].transport_type, path[1].transport_type);
        assert_eq!(path[0].transport_type, 1);
        assert_eq!(path[1].transport_type, 3);
    }

    #[test]
    fn test_path_builder_censorship_resistance() {
        let mut builder =
            MultiTransportPathBuilder::new(CarrierSelectionStrategy::CensorshipResistance);
        builder.add_hop_carriers(vec![make_vector(1, 100, 50), make_vector(2, 250, 30)]);
        let path = builder.build();
        assert_eq!(path[0].transport_type, 2); // highest censorship score
    }

    #[test]
    fn test_path_builder_bandwidth() {
        let mut builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::Bandwidth);
        builder.add_hop_carriers(vec![make_vector(1, 100, 50), make_vector(2, 100, 200)]);
        let path = builder.build();
        assert_eq!(path[0].transport_type, 2); // highest bandwidth
    }

    #[test]
    fn test_path_builder_balanced() {
        let mut builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::Balanced);
        builder.add_hop_carriers(vec![make_vector(1, 200, 50), make_vector(2, 150, 80)]);
        let path = builder.build();
        assert_eq!(path.len(), 1);
    }

    #[test]
    fn test_compute_diversity() {
        let path = vec![
            make_vector(1, 200, 50),
            make_vector(2, 200, 50),
            make_vector(1, 200, 50),
        ];
        assert_eq!(MultiTransportPathBuilder::compute_diversity(&path), 2);
    }

    #[test]
    fn test_compute_diversity_empty() {
        assert_eq!(MultiTransportPathBuilder::compute_diversity(&[]), 0);
    }

    // -- RouteRotator tests --

    #[test]
    fn test_rotator_should_rotate_time_based() {
        let config = RotationConfig {
            interval: 100,
            trigger: RotationTrigger::TimeBased,
            seamless: true,
            grace_period: 10,
        };
        let mut rotator = RouteRotator::new(config);
        rotator.set_route([0x01; 32], 100);
        assert!(!rotator.should_rotate(150));
        assert!(!rotator.should_rotate(199));
        assert!(rotator.should_rotate(200));
        assert!(rotator.should_rotate(300));
    }

    #[test]
    fn test_rotator_seamless_rotation() {
        let config = RotationConfig {
            interval: 100,
            trigger: RotationTrigger::TimeBased,
            seamless: true,
            grace_period: 10,
        };
        let mut rotator = RouteRotator::new(config);
        rotator.set_route([0x01; 32], 100);

        // Start rotation
        assert!(rotator.start_rotation([0x02; 32]));
        assert!(rotator.rotation_in_progress);
        assert_eq!(rotator.next_route, Some([0x02; 32]));
        assert_eq!(rotator.current_route, Some([0x01; 32])); // still active

        // Complete rotation
        assert!(rotator.complete_rotation(200));
        assert_eq!(rotator.current_route, Some([0x02; 32]));
        assert!(!rotator.rotation_in_progress);
    }

    #[test]
    fn test_rotator_non_seamless() {
        let config = RotationConfig {
            interval: 100,
            trigger: RotationTrigger::TimeBased,
            seamless: false,
            grace_period: 10,
        };
        let mut rotator = RouteRotator::new(config);
        rotator.set_route([0x01; 32], 100);

        assert!(rotator.start_rotation([0x02; 32]));
        assert!(!rotator.rotation_in_progress); // immediate switch
        assert_eq!(rotator.current_route, Some([0x02; 32]));
    }

    #[test]
    fn test_rotator_no_double_rotation() {
        let config = RotationConfig::default();
        let mut rotator = RouteRotator::new(config);
        rotator.set_route([0x01; 32], 100);

        assert!(rotator.start_rotation([0x02; 32]));
        assert!(!rotator.start_rotation([0x03; 32])); // already rotating
    }

    #[test]
    fn test_rotator_complete_without_start() {
        let config = RotationConfig::default();
        let mut rotator = RouteRotator::new(config);
        assert!(!rotator.complete_rotation(100)); // no rotation in progress
    }

    #[test]
    fn test_rotator_grace_period() {
        let config = RotationConfig {
            interval: 100,
            trigger: RotationTrigger::TimeBased,
            seamless: true,
            grace_period: 50,
        };
        let rotator = RouteRotator::new(config);
        assert!(rotator.is_in_grace_period(120, 100)); // 20 < 50
        assert!(!rotator.is_in_grace_period(160, 100)); // 60 >= 50
    }

    #[test]
    fn test_rotation_config_default() {
        let config = RotationConfig::default();
        assert_eq!(config.interval, 300);
        assert_eq!(config.trigger, RotationTrigger::TimeBased);
        assert!(config.seamless);
        assert_eq!(config.grace_period, 30);
    }

    // -- Identity preservation tests --

    #[test]
    fn test_identity_preservation_same() {
        assert!(verify_identity_preservation(&[0xAA; 32], &[0xAA; 32]));
    }

    #[test]
    fn test_identity_preservation_different() {
        assert!(!verify_identity_preservation(&[0xAA; 32], &[0xBB; 32]));
    }

    // -- Transport diversity score tests --

    #[test]
    fn test_diversity_score_all_different() {
        let vectors = vec![
            make_vector(1, 200, 50),
            make_vector(2, 200, 50),
            make_vector(3, 200, 50),
        ];
        assert_eq!(compute_transport_diversity_score(&vectors), 100);
    }

    #[test]
    fn test_diversity_score_all_same() {
        let vectors = vec![
            make_vector(1, 200, 50),
            make_vector(1, 200, 50),
            make_vector(1, 200, 50),
        ];
        assert_eq!(compute_transport_diversity_score(&vectors), 33);
    }

    #[test]
    fn test_diversity_score_empty() {
        assert_eq!(compute_transport_diversity_score(&[]), 0);
    }

    #[test]
    fn test_diversity_score_mixed() {
        let vectors = vec![
            make_vector(1, 200, 50),
            make_vector(2, 200, 50),
            make_vector(1, 200, 50),
            make_vector(2, 200, 50),
        ];
        assert_eq!(compute_transport_diversity_score(&vectors), 50); // 2/4 * 100
    }
}
