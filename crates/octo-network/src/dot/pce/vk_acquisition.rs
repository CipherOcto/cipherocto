//! Live manifest-chain fetch driver and acquisition start bounds
//! (RFC-0854p-b §3).
//!
//! [`acquire_manifest_chain`] implements the §3 chain-acquisition procedure
//! over a [`VkFetchTransport`] port. The port is the narrow boundary to the
//! node's existing DGP peer links: it sends a directed
//! `VkManifestFetch = 0x000A` object to one directly connected peer and
//! delivers received `VkManifest = 0x0009` objects together with the link on
//! which each was received. Timing, peer choice and arrival order are Class C;
//! every candidate is verified under the caller's `ProvisionedVkAuthority`
//! through RFC-0854p-a §8 steps 1–6 and resolved through §8 step 7–9.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use crate::dgp::domain::GossipScope;
use crate::dot::pce::vk::{
    resolve_vk_manifest, validate_vk_manifest_individually, AcceptedVkManifest,
    IndividuallyValidManifest, ResolvedVk, VkError,
};
use crate::dot::pce::vk_context::ProvisionedVkAuthority;
use crate::dot::pce::vk_fetch::{VkManifestFetch, MAX_CHAIN_FETCH, VK_MANIFEST_FETCH_VERSION};
use crate::dot::pce::vk_retention::MissionKey;

/// A `VkManifest = 0x0009` object received on a peer link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedManifest {
    /// Directly connected peer link on which the object arrived.
    pub link_peer: [u8; 32],
    /// Domain copied from the enclosing `GossipObject`.
    pub domain: crate::dgp::domain::GossipDomainId,
    /// Canonical manifest payload bytes from the `GossipObject`.
    pub payload: Vec<u8>,
}

/// Narrow boundary to the node's directly connected DGP peer links for
/// RFC-0854p-b §3 fetch.
///
/// Implementors send `VkManifestFetch` as a directed `GossipObject` to one
/// named peer with `FLAG_DIRECTED` and `ttl_hops = 1` (the
/// [`VkManifestFetch::to_gossip_object`] builder supplies the carrier and the
/// transport signs it), and deliver received `VkManifest` objects with their
/// `GossipObject.domain_id` and receiving link. The transport does not
/// dispatch ordinary manifests itself; the driver returns unhandled ones in
/// [`ChainFetchOutcome::unhandled`].
pub trait VkFetchTransport {
    type Error: std::fmt::Display;

    /// Directly connected peers available for the next request.
    fn connected_peers(&self) -> Vec<[u8; 32]>;

    /// Send one fetch request on `peer`'s directed peer link.
    fn send_fetch(&mut self, peer: [u8; 32], request: &VkManifestFetch) -> Result<(), Self::Error>;

    /// Wait up to `wait` for the next received `VkManifest` object; `None`
    /// when the window expires.
    fn next_manifest(&mut self, wait: Duration) -> Result<Option<ReceivedManifest>, Self::Error>;
}

/// Context for one chain acquisition (RFC-0854p-b §3).
#[derive(Debug, Clone, Copy)]
pub struct ChainFetchContext<'a> {
    pub network_id: u32,
    pub mission_id: [u8; 32],
    pub authority: &'a ProvisionedVkAuthority,
    pub current_epoch: u64,
    /// Whether the mission is in the node's served-mission set (§1, §3).
    pub served: bool,
}

/// One manifest accepted during an acquisition, with its canonical bytes so
/// the caller can retain and forward it (§7).
#[derive(Debug, Clone)]
pub struct AcceptedChainEntry {
    pub canonical_bytes: Vec<u8>,
    pub resolved: ResolvedVk,
}

/// Completion status of a successful chain acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainFetchStatus {
    /// Every link resolved and the target is now accepted.
    TargetAccepted,
    /// Ordinary gossip already advanced `last_accepted` to the target.
    TargetAlreadyAccepted,
}

/// Refusal of a chain acquisition (RFC-0854p-b §3, §10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainFetchError {
    /// The target manifest failed §8 steps 1–6 (not individually valid).
    TargetNotIndividuallyValid(VkError),
    /// The target already passes §8 under the held state; there is no step-7
    /// refusal from which to run a chain acquisition.
    TargetNotRefusedAtStepSeven,
    /// The mission is not in the node's served-mission set (§1, §3).
    MissionNotServed,
    /// A configured per-mission or per-peer acquisition start bound is
    /// exhausted for the current window (§3).
    StartBoundExhausted,
    /// Invalid local acquisition configuration.
    InvalidConfiguration(String),
    /// The transport failed while sending or receiving.
    Transport(String),
    /// A §8 refusal (the step-1 precondition, a step-4 resolution, or
    /// `ChainFetchLimit`).
    Vk(VkError),
}

impl std::fmt::Display for ChainFetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TargetNotIndividuallyValid(e) => {
                write!(f, "target manifest is not individually valid: {e}")
            }
            Self::TargetNotRefusedAtStepSeven => {
                write!(f, "target manifest is not refused at RFC-0854p-a §8 step 7")
            }
            Self::MissionNotServed => write!(f, "mission is not in the served-mission set"),
            Self::StartBoundExhausted => {
                write!(
                    f,
                    "acquisition start bound exhausted for the current window"
                )
            }
            Self::InvalidConfiguration(detail) => {
                write!(f, "invalid acquisition configuration: {detail}")
            }
            Self::Transport(detail) => write!(f, "fetch transport error: {detail}"),
            Self::Vk(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ChainFetchError {}

/// Result of [`acquire_manifest_chain`].
///
/// `accepted` and `unhandled` are populated on both success and refusal:
/// manifests accepted by successful resolutions before a later link fails
/// remain accepted (§3 step 4, §10), and ordinary-gossip manifests processed
/// during the acquisition are also returned.
#[derive(Debug)]
pub struct ChainFetchOutcome {
    pub accepted: Vec<AcceptedChainEntry>,
    pub unhandled: Vec<ReceivedManifest>,
    pub result: Result<ChainFetchStatus, ChainFetchError>,
}

impl ChainFetchOutcome {
    fn new() -> Self {
        Self {
            accepted: Vec::new(),
            unhandled: Vec::new(),
            result: Err(ChainFetchError::Transport("acquisition not started".into())),
        }
    }
}

/// Local acquisition-start bounds (RFC-0854p-b §3 "Acquisition start bounds").
///
/// Bounds how often an acquisition may start per served mission and per
/// responder peer link within a configured window: at most one
/// current-manifest start and `max_chain_starts_per_mission` chain starts per
/// mission per window, and `max_starts_per_peer_link` starts of either kind
/// against one peer link per window. A chain acquisition counts one start
/// against its mission when it starts and one against each peer link to which
/// it sends a request (repeated requests to the same link within one
/// acquisition count once).
#[derive(Debug, Clone)]
pub struct AcquisitionStartLimiter {
    window: Duration,
    max_chain_starts_per_mission: u16,
    max_starts_per_peer_link: u16,
    chain_starts: BTreeMap<MissionKey, Vec<Instant>>,
    current_starts: BTreeMap<MissionKey, Vec<Instant>>,
    peer_starts: BTreeMap<[u8; 32], Vec<Instant>>,
}

impl AcquisitionStartLimiter {
    /// Configure the start window and limits; every count bound must be at
    /// least 1 and the window non-zero.
    pub fn new(
        window: Duration,
        max_chain_starts_per_mission: u16,
        max_starts_per_peer_link: u16,
    ) -> Result<Self, ChainFetchError> {
        if window.is_zero() {
            return Err(ChainFetchError::InvalidConfiguration(
                "acquisition start window must be non-zero".into(),
            ));
        }
        if max_chain_starts_per_mission == 0 || max_starts_per_peer_link == 0 {
            return Err(ChainFetchError::InvalidConfiguration(
                "acquisition start limits must be at least 1".into(),
            ));
        }
        Ok(Self {
            window,
            max_chain_starts_per_mission,
            max_starts_per_peer_link,
            chain_starts: BTreeMap::new(),
            current_starts: BTreeMap::new(),
            peer_starts: BTreeMap::new(),
        })
    }

    fn prune_vec(times: &mut Vec<Instant>, now: Instant, window: Duration) {
        times.retain(|t| now.checked_duration_since(*t).is_some_and(|d| d < window));
    }

    /// Record one chain-acquisition start for `mission_key`; returns `false`
    /// when its per-mission chain-start bound is exhausted for the window.
    pub fn try_record_chain_start(&mut self, now: Instant, mission_key: MissionKey) -> bool {
        let window = self.window;
        let times = self.chain_starts.entry(mission_key).or_default();
        Self::prune_vec(times, now, window);
        if times.len() >= self.max_chain_starts_per_mission as usize {
            return false;
        }
        times.push(now);
        true
    }

    /// Record one current-manifest acquisition start for `mission_key`;
    /// returns `false` when the mission already started one in the window
    /// (RFC-0854p-b §3 allows at most one per mission per window).
    pub fn try_record_current_start(&mut self, now: Instant, mission_key: MissionKey) -> bool {
        let window = self.window;
        let times = self.current_starts.entry(mission_key).or_default();
        Self::prune_vec(times, now, window);
        if !times.is_empty() {
            return false;
        }
        times.push(now);
        true
    }

    /// Whether `peer` has remaining per-peer-link start capacity.
    pub fn peer_has_capacity(&mut self, now: Instant, peer: [u8; 32]) -> bool {
        let window = self.window;
        let times = self.peer_starts.entry(peer).or_default();
        Self::prune_vec(times, now, window);
        times.len() < self.max_starts_per_peer_link as usize
    }

    /// Record one peer-link start; returns `false` when the link's bound is
    /// exhausted for the window.
    pub fn try_record_peer_start(&mut self, now: Instant, peer: [u8; 32]) -> bool {
        if !self.peer_has_capacity(now, peer) {
            return false;
        }
        self.peer_starts.entry(peer).or_default().push(now);
        true
    }
}

fn step7_check(
    meta: &IndividuallyValidManifest,
    last_accepted: Option<AcceptedVkManifest>,
) -> Result<(), VkError> {
    match last_accepted {
        None => {
            if let Some(actual) = meta.previous_vk_root {
                return Err(VkError::PreviousRootMismatch {
                    expected: [0u8; 32],
                    actual,
                });
            }
        }
        Some(previous) => {
            if meta.previous_vk_root != Some(previous.vk_root) {
                return Err(VkError::PreviousRootMismatch {
                    expected: previous.vk_root,
                    actual: meta.previous_vk_root.unwrap_or([0u8; 32]),
                });
            }
            if meta.epoch <= previous.epoch {
                return Err(VkError::NonMonotonicEpoch {
                    expected_greater_than: previous.epoch,
                    actual: meta.epoch,
                });
            }
        }
    }
    Ok(())
}

fn is_same_mission_domain(
    domain: &crate::dgp::domain::GossipDomainId,
    ctx: &ChainFetchContext<'_>,
) -> bool {
    domain.scope == GossipScope::MISSION
        && domain.network_id == ctx.network_id
        && domain.mission_id == ctx.mission_id
}

fn is_target(accepted: AcceptedVkManifest, target: &IndividuallyValidManifest) -> bool {
    accepted.vk_root == target.vk_root && accepted.epoch == target.epoch
}

/// Run RFC-0854p-b §3's chain-acquisition procedure for target `target_bytes`.
///
/// The target must be individually valid but fail §8 step 7 under `held`;
/// `context.served` must be true. `reply_window` is the local Class C wait
/// window `W` for each round. `limiter` enforces the acquisition-start bounds
/// and is consulted at acquisition start and for each new peer link used.
///
/// The caller applies every entry in [`ChainFetchOutcome::accepted`] in order
/// to its retention store and forwards each accepted manifest (§7), including
/// entries returned on a refused acquisition. [`ChainFetchOutcome::unhandled`]
/// holds manifests for other missions or scopes that the caller routes as
/// ordinary §8 manifests.
pub fn acquire_manifest_chain<T: VkFetchTransport>(
    transport: &mut T,
    context: ChainFetchContext<'_>,
    held: Option<AcceptedVkManifest>,
    target_bytes: &[u8],
    reply_window: Duration,
    limiter: &mut AcquisitionStartLimiter,
) -> ChainFetchOutcome {
    let mut outcome = ChainFetchOutcome::new();

    if !context.served {
        outcome.result = Err(ChainFetchError::MissionNotServed);
        return outcome;
    }

    // Step 1 precondition: T is individually valid (steps 1–6).
    let target_meta = match validate_vk_manifest_individually(
        target_bytes,
        context.network_id,
        &context.mission_id,
        context.authority,
    ) {
        Ok(meta) => meta,
        Err(error) => {
            outcome.result = Err(ChainFetchError::TargetNotIndividuallyValid(error));
            return outcome;
        }
    };

    // Step 7 outcome of T against the held manifest.
    let target_step7_error = match step7_check(&target_meta, held) {
        Ok(()) => {
            outcome.result = Err(ChainFetchError::TargetNotRefusedAtStepSeven);
            return outcome;
        }
        Err(error) => error,
    };

    // Step 1 preconditions that refuse without sending a fetch.
    let cursor = match &target_step7_error {
        VkError::NonMonotonicEpoch { .. } => {
            outcome.result = Err(ChainFetchError::Vk(target_step7_error));
            return outcome;
        }
        VkError::PreviousRootMismatch { .. } => {
            if let Some(h) = held {
                if target_meta.epoch <= h.epoch
                    || target_meta.previous_vk_root.is_none()
                    || target_meta.epoch <= h.epoch.saturating_add(1)
                {
                    outcome.result = Err(ChainFetchError::Vk(target_step7_error));
                    return outcome;
                }
            } else if target_meta.epoch == 0 {
                outcome.result = Err(ChainFetchError::Vk(target_step7_error));
                return outcome;
            }
            match target_meta.previous_vk_root {
                Some(root) => root,
                None => {
                    // held is None and previous_vk_root is None would have passed
                    // step 7; unreachable, but refuse rather than fetch.
                    outcome.result = Err(ChainFetchError::Vk(target_step7_error));
                    return outcome;
                }
            }
        }
        _ => {
            outcome.result = Err(ChainFetchError::TargetNotIndividuallyValid(
                target_step7_error,
            ));
            return outcome;
        }
    };

    // Record the per-mission acquisition start.
    if !limiter.try_record_chain_start(Instant::now(), (context.network_id, context.mission_id)) {
        outcome.result = Err(ChainFetchError::StartBoundExhausted);
        return outcome;
    }

    let mut held = held;
    let mut pending: Vec<(Vec<u8>, IndividuallyValidManifest)> =
        vec![(target_bytes.to_vec(), target_meta.clone())];
    let mut cursor = Some(cursor);
    let mut peers_sent: BTreeSet<[u8; 32]> = BTreeSet::new();
    let mut candidates_decoded: usize = 0;
    let mut rounds: usize = 0;
    let mut chain_complete = false;
    let mut chain_refusal: Option<VkError> = None;
    let mut transport_failed = false;

    while rounds < MAX_CHAIN_FETCH && !chain_complete && chain_refusal.is_none() {
        rounds += 1;
        let wanted_root = match cursor {
            Some(root) => root,
            None => {
                // Should only be None after completion, handled in the loop.
                break;
            }
        };

        // Step 2a: choose a directly connected peer with remaining per-peer
        // start capacity (or one already counted for this acquisition) and
        // send the request.
        let mut selected_peer = None;
        for peer in transport.connected_peers() {
            if peers_sent.contains(&peer) {
                selected_peer = Some(peer);
                break;
            }
            let now = Instant::now();
            if limiter.peer_has_capacity(now, peer) && limiter.try_record_peer_start(now, peer) {
                selected_peer = Some(peer);
                break;
            }
        }
        if let Some(peer) = selected_peer {
            peers_sent.insert(peer);
            let request = VkManifestFetch {
                version: VK_MANIFEST_FETCH_VERSION,
                network_id: context.network_id,
                mission_id: context.mission_id,
                wanted_vk_root: Some(wanted_root),
            };
            if let Err(error) = transport.send_fetch(peer, &request) {
                outcome.result = Err(ChainFetchError::Transport(error.to_string()));
                transport_failed = true;
                break;
            }
        }

        // Step 2b/2c: wait for a candidate over W, handling ordinary gossip
        // and other-mission manifests meanwhile.
        let deadline = Instant::now() + reply_window;
        loop {
            let now = Instant::now();
            let remaining = match deadline.checked_duration_since(now) {
                Some(remaining) if !remaining.is_zero() => remaining,
                _ => break,
            };
            let event = match transport.next_manifest(remaining) {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(error) => {
                    outcome.result = Err(ChainFetchError::Transport(error.to_string()));
                    transport_failed = true;
                    break;
                }
            };
            if transport_failed {
                break;
            }

            let same_mission = is_same_mission_domain(&event.domain, &context);
            let request_sent_link = peers_sent.contains(&event.link_peer);

            if same_mission && request_sent_link {
                if candidates_decoded >= MAX_CHAIN_FETCH {
                    // Drop without decoding; budget spent.
                    continue;
                }
                candidates_decoded += 1;
                let meta = match validate_vk_manifest_individually(
                    &event.payload,
                    context.network_id,
                    &context.mission_id,
                    context.authority,
                ) {
                    Ok(meta) => meta,
                    Err(_) => continue,
                };
                if meta.vk_root != wanted_root {
                    continue;
                }
                let oldest_epoch = pending[0].1.epoch;
                if meta.epoch >= oldest_epoch {
                    continue;
                }
                pending.insert(0, (event.payload, meta.clone()));
                cursor = meta.previous_vk_root;

                if let Some(h) = held {
                    if cursor == Some(h.vk_root) {
                        chain_complete = true;
                        break;
                    }
                }
                if cursor.is_none() {
                    if held.is_none() {
                        chain_complete = true;
                        break;
                    } else {
                        // The chain does not extend the held root; discard the
                        // whole pending chain and stop (PreviousRootMismatch).
                        pending.clear();
                        let expected = held.map_or([0u8; 32], |h| h.vk_root);
                        chain_refusal = Some(VkError::PreviousRootMismatch {
                            expected,
                            actual: [0u8; 32],
                        });
                        break;
                    }
                }
                break;
            }

            // Ordinary manifest handling.
            if same_mission {
                match resolve_vk_manifest(
                    &event.payload,
                    context.network_id,
                    &context.mission_id,
                    context.authority,
                    context.current_epoch,
                    held,
                ) {
                    Ok(resolved) => {
                        held = Some(resolved.accepted);
                        let target_accepted = is_target(resolved.accepted, &target_meta);
                        let chain_connected = cursor == Some(resolved.accepted.vk_root);
                        outcome.accepted.push(AcceptedChainEntry {
                            canonical_bytes: event.payload,
                            resolved,
                        });
                        if target_accepted || chain_connected {
                            chain_complete = true;
                            break;
                        }
                    }
                    Err(_) => {
                        // Ordinary refusal leaves state unchanged and does not
                        // advance or fail the acquisition.
                    }
                }
            } else {
                outcome.unhandled.push(event);
            }
        }
        if transport_failed {
            break;
        }
        if chain_complete || chain_refusal.is_some() {
            break;
        }
    }

    if transport_failed {
        return outcome;
    }

    if let Some(error) = chain_refusal {
        outcome.result = Err(ChainFetchError::Vk(error));
        return outcome;
    }

    if !chain_complete {
        // Step 3: 16 rounds without completion; refuse without step 4.
        outcome.result = Err(ChainFetchError::Vk(VkError::ChainFetchLimit {
            limit: MAX_CHAIN_FETCH,
        }));
        return outcome;
    }

    // Step 4: resolve pending oldest-first against the then-current held state.
    if let Some(current) = held {
        if is_target(current, &target_meta) {
            outcome.result = Ok(ChainFetchStatus::TargetAlreadyAccepted);
            return outcome;
        }
    }

    for (bytes, meta) in pending {
        if let Some(current) = held {
            if is_target(current, &target_meta) {
                outcome.result = Ok(ChainFetchStatus::TargetAlreadyAccepted);
                return outcome;
            }
            if meta.epoch <= current.epoch {
                continue;
            }
        }
        match resolve_vk_manifest(
            &bytes,
            context.network_id,
            &context.mission_id,
            context.authority,
            context.current_epoch,
            held,
        ) {
            Ok(resolved) => {
                let accepted = resolved.accepted;
                held = Some(accepted);
                outcome.accepted.push(AcceptedChainEntry {
                    canonical_bytes: bytes,
                    resolved,
                });
                if is_target(accepted, &target_meta) {
                    outcome.result = Ok(ChainFetchStatus::TargetAccepted);
                    return outcome;
                }
            }
            Err(error) => {
                // Manifests resolved before this refusal remain accepted.
                outcome.result = Err(ChainFetchError::Vk(error));
                return outcome;
            }
        }
    }

    if let Some(current) = held {
        if is_target(current, &target_meta) {
            outcome.result = Ok(ChainFetchStatus::TargetAccepted);
            return outcome;
        }
    }

    // No pending manifest remains and last_accepted is not T: end without
    // accepting T; the caller keeps T's §8 step 7 refusal.
    outcome.result = Err(ChainFetchError::Vk(target_step7_error));
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    use crate::dgp::domain::GossipDomainId;
    use crate::dot::pce::proof_type::ProofSystemId;
    use crate::dot::pce::vk::{vk_signing_public_key, vk_signing_seed, VkManifest, VkRecord};

    const MISSION: [u8; 32] = [0x11; 32];

    fn conformant_stwo_key() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        for limb in 0u32..8 {
            out.extend_from_slice(&limb.to_be_bytes());
        }
        out
    }

    fn signing_seed() -> [u8; 32] {
        vk_signing_seed(&[0x42; 32], &MISSION)
    }

    fn authority() -> ProvisionedVkAuthority {
        ProvisionedVkAuthority::single_key(vk_signing_public_key(&signing_seed()))
    }

    fn manifest_bytes(epoch: u64, previous_vk_root: Option<[u8; 32]>, variant: u32) -> Vec<u8> {
        let mut manifest = VkManifest {
            version: 0x0001,
            network_id: 1,
            mission_id: MISSION,
            epoch,
            records: vec![VkRecord {
                proof_system_id: ProofSystemId::STWO.as_u16(),
                vk_version: variant,
                verification_key: conformant_stwo_key(),
                status: 0x00,
                valid_from_epoch: 0,
                valid_until_epoch: None,
                revoked_at_epoch: None,
            }],
            vk_root: [0u8; 32],
            previous_vk_root,
            signature: [0u8; 64],
        };
        manifest.vk_root = manifest.compute_vk_root().unwrap();
        manifest.sign_with_seed(&signing_seed()).unwrap();
        manifest.to_canonical_dcs_bytes().unwrap()
    }

    fn root_of(bytes: &[u8]) -> [u8; 32] {
        VkManifest::from_canonical_dcs_bytes(bytes).unwrap().vk_root
    }

    fn accepted(epoch: u64, vk_root: [u8; 32]) -> AcceptedVkManifest {
        AcceptedVkManifest { epoch, vk_root }
    }

    fn domain() -> GossipDomainId {
        GossipDomainId::new(1, MISSION, GossipScope::MISSION)
    }

    struct MockTransport {
        peers: Vec<[u8; 32]>,
        sent: Vec<([u8; 32], VkManifestFetch)>,
        replies: VecDeque<ReceivedManifest>,
    }

    impl MockTransport {
        fn new(peers: Vec<[u8; 32]>) -> Self {
            Self {
                peers,
                sent: Vec::new(),
                replies: VecDeque::new(),
            }
        }

        fn push(&mut self, link_peer: [u8; 32], payload: Vec<u8>) {
            self.replies.push_back(ReceivedManifest {
                link_peer,
                domain: domain(),
                payload,
            });
        }
    }

    impl VkFetchTransport for MockTransport {
        type Error = String;

        fn connected_peers(&self) -> Vec<[u8; 32]> {
            self.peers.clone()
        }

        fn send_fetch(
            &mut self,
            peer: [u8; 32],
            request: &VkManifestFetch,
        ) -> Result<(), Self::Error> {
            self.sent.push((peer, request.clone()));
            Ok(())
        }

        fn next_manifest(
            &mut self,
            _wait: Duration,
        ) -> Result<Option<ReceivedManifest>, Self::Error> {
            Ok(self.replies.pop_front())
        }
    }

    fn context(authority: &ProvisionedVkAuthority) -> ChainFetchContext<'_> {
        ChainFetchContext {
            network_id: 1,
            mission_id: MISSION,
            authority,
            current_epoch: 10,
            served: true,
        }
    }

    fn limiter() -> AcquisitionStartLimiter {
        AcquisitionStartLimiter::new(Duration::from_secs(60), 4, 4).unwrap()
    }

    #[test]
    fn chain_acquisition_resolves_predecessor_and_target() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);
        let held = Some(accepted(0, root_of(&m0)));

        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        transport.push([0xAA; 32], m1.clone());

        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            held,
            &m2,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(outcome.result, Ok(ChainFetchStatus::TargetAccepted));
        assert_eq!(outcome.accepted.len(), 2);
        assert_eq!(outcome.accepted[0].canonical_bytes, m1);
        assert_eq!(outcome.accepted[1].canonical_bytes, m2);
        assert_eq!(transport.sent.len(), 1);
        assert_eq!(transport.sent[0].1.wanted_vk_root, Some(root_of(&m1)));
    }

    #[test]
    fn chain_acquisition_without_reply_hits_limit() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &m2,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::ChainFetchLimit { limit: 16 }))
        );
        assert!(outcome.accepted.is_empty());
        assert_eq!(transport.sent.len(), MAX_CHAIN_FETCH);
    }

    #[test]
    fn chain_acquisition_preconditions_refuse_without_fetch() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);

        // Non-served mission.
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let mut ctx = context(&authority);
        ctx.served = false;
        let outcome = acquire_manifest_chain(
            &mut transport,
            ctx,
            None,
            &m0,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(outcome.result, Err(ChainFetchError::MissionNotServed));
        assert!(transport.sent.is_empty());

        // Target already passes step 7.
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            None,
            &m0,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(
            outcome.result,
            Err(ChainFetchError::TargetNotRefusedAtStepSeven)
        );
        assert!(transport.sent.is_empty());

        // Target epoch at or below the held epoch refuses PreviousRootMismatch.
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(5, root_of(&m1))),
            &m0,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert!(matches!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::PreviousRootMismatch { .. }))
        ));
        assert!(transport.sent.is_empty());

        // NonMonotonicEpoch refuses without a fetch.
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(5, root_of(&m0))),
            &m1,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert!(matches!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::NonMonotonicEpoch { .. }))
        ));
        assert!(transport.sent.is_empty());

        // No integer predecessor epoch exists: held epoch 0 and target epoch 1
        // with a different previous root refuses without a fetch.
        let alt = manifest_bytes(0, None, 2);
        let target_at_next_epoch = manifest_bytes(1, Some(root_of(&alt)), 3);
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &target_at_next_epoch,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert!(matches!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::PreviousRootMismatch { .. }))
        ));
        assert!(transport.sent.is_empty());

        // No integer predecessor epoch exists below epoch 0 when held is None.
        let target_at_epoch_zero = manifest_bytes(0, Some([0x99; 32]), 4);
        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            None,
            &target_at_epoch_zero,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert!(matches!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::PreviousRootMismatch { .. }))
        ));
        assert!(transport.sent.is_empty());
    }

    #[test]
    fn chain_acquisition_refuses_first_manifest_not_extending_held_root() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);
        // Same records as m1 (same vk_root) but previous_vk_root = None and
        // epoch 1 < target epoch 2: matches the requested root but ends the
        // chain at a first manifest that does not extend the held root.
        let first_duplicate = manifest_bytes(1, None, 2);

        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        transport.push([0xAA; 32], first_duplicate);

        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &m2,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert!(matches!(
            outcome.result,
            Err(ChainFetchError::Vk(VkError::PreviousRootMismatch { .. }))
        ));
        assert!(transport.sent.len() == 1);
    }

    #[test]
    fn chain_acquisition_ignores_wrong_root_and_bad_candidates() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);
        let unrelated = manifest_bytes(1, None, 9);

        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        // Wrong root, then malformed bytes, then the right predecessor.
        transport.push([0xAA; 32], unrelated);
        transport.push([0xAA; 32], vec![0u8; 4]);
        transport.push([0xAA; 32], m1);

        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &m2,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(outcome.result, Ok(ChainFetchStatus::TargetAccepted));
        assert_eq!(outcome.accepted.len(), 2);
    }

    #[test]
    fn chain_acquisition_handles_ordinary_gossip_and_other_missions() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);

        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        // A manifest for another mission on the request-sent link is unhandled.
        transport.replies.push_back(ReceivedManifest {
            link_peer: [0xAA; 32],
            domain: GossipDomainId::new(1, [0x22; 32], GossipScope::MISSION),
            payload: m0.clone(),
        });
        // Ordinary gossip on a link to which no request was sent advances the
        // held chain to m1, completing the chain connection.
        transport.replies.push_back(ReceivedManifest {
            link_peer: [0xBB; 32],
            domain: domain(),
            payload: m1.clone(),
        });

        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &m2,
            Duration::from_millis(1),
            &mut limiter(),
        );
        assert_eq!(outcome.result, Ok(ChainFetchStatus::TargetAccepted));
        assert_eq!(outcome.unhandled.len(), 1);
        assert_eq!(outcome.unhandled[0].domain.mission_id, [0x22; 32]);
        // m1 was accepted by ordinary gossip, m2 resolved at step 4.
        assert_eq!(outcome.accepted.len(), 2);
        assert_eq!(outcome.accepted[0].canonical_bytes, m1);
        assert_eq!(outcome.accepted[1].canonical_bytes, m2);
    }

    #[test]
    fn start_bounds_limit_starts_and_reset_after_window() {
        let mut limiter = AcquisitionStartLimiter::new(Duration::from_secs(10), 1, 1).unwrap();
        let now = Instant::now();
        let key = (1, MISSION);
        assert!(limiter.try_record_chain_start(now, key));
        assert!(!limiter.try_record_chain_start(now, key));
        assert!(limiter.try_record_current_start(now, key));
        assert!(!limiter.try_record_current_start(now, key));
        assert!(limiter.peer_has_capacity(now, [0xAA; 32]));
        assert!(limiter.try_record_peer_start(now, [0xAA; 32]));
        assert!(!limiter.peer_has_capacity(now, [0xAA; 32]));
        // Independent mission and peer have their own capacity.
        assert!(limiter.try_record_chain_start(now, (1, [0x22; 32])));
        assert!(limiter.peer_has_capacity(now, [0xBB; 32]));

        // After the window, capacity is restored.
        let later = now + Duration::from_secs(11);
        assert!(limiter.try_record_chain_start(later, key));
        assert!(limiter.try_record_current_start(later, key));
        assert!(limiter.peer_has_capacity(later, [0xAA; 32]));
    }

    #[test]
    fn start_limiter_exhaustion_refuses_before_fetch() {
        let authority = authority();
        let m0 = manifest_bytes(0, None, 1);
        let m1 = manifest_bytes(1, Some(root_of(&m0)), 2);
        let m2 = manifest_bytes(2, Some(root_of(&m1)), 3);
        let mut limiter = AcquisitionStartLimiter::new(Duration::from_secs(60), 1, 1).unwrap();
        let key = (1, MISSION);
        assert!(limiter.try_record_chain_start(Instant::now(), key));

        let mut transport = MockTransport::new(vec![[0xAA; 32]]);
        let outcome = acquire_manifest_chain(
            &mut transport,
            context(&authority),
            Some(accepted(0, root_of(&m0))),
            &m2,
            Duration::from_millis(1),
            &mut limiter,
        );
        assert_eq!(outcome.result, Err(ChainFetchError::StartBoundExhausted));
        assert!(transport.sent.is_empty());
    }
}
