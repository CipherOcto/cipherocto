//! Verification-key manifest chain-fetch request (RFC-0854p-b §3).
//!
//! A [`VkManifestFetch`] is a DCS struct with field ids 1–4 in order. The
//! response is an ordinary `VkManifest = 0x0009` object on the same peer link;
//! there is no response object type.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use crate::dgp::domain::{GossipDomainId, GossipScope};
use crate::dgp::object::{
    GossipObject, FLAG_DIRECTED, GOSSIP_OBJECT_TYPE_VK_MANIFEST,
    GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH,
};
use crate::dot::pce::vk::VkError;
use crate::dot::pce::vk_retention::VkRetentionStore;

/// Fetch request format version (RFC-0854p-b §3).
pub const VK_MANIFEST_FETCH_VERSION: u16 = 0x0001;

/// Maximum chain-fetch rounds and decoded candidates per acquisition.
pub const MAX_CHAIN_FETCH: usize = 16;

/// Local configuration refusal for a fetch responder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VkFetchConfigError {
    InvalidBound(&'static str),
}

impl std::fmt::Display for VkFetchConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBound(name) => write!(f, "{name} must be at least 1"),
        }
    }
}

impl std::error::Error for VkFetchConfigError {}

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

impl VkManifestFetch {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(87);
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&self.network_id.to_be_bytes());
        out.extend_from_slice(&3u32.to_be_bytes());
        out.extend_from_slice(&self.mission_id);
        out.extend_from_slice(&4u32.to_be_bytes());
        match &self.wanted_vk_root {
            Some(root) => {
                out.push(0x01);
                out.extend_from_slice(root);
            }
            None => out.push(0x00),
        }
        out
    }

    /// Canonical DCS encoding: 55 bytes when `wanted_vk_root = None`, 87 bytes
    /// when `Some`.
    pub fn to_canonical_dcs_bytes(&self) -> Result<Vec<u8>, VkError> {
        if self.version != VK_MANIFEST_FETCH_VERSION {
            return Err(VkError::Malformed(format!(
                "VkManifestFetch version {:#06x} != 0x0001",
                self.version
            )));
        }
        Ok(self.encode())
    }

    /// Decode fields 1–4 in order with no trailing bytes.
    ///
    /// An unsupported version or malformed payload is refused as
    /// [`VkError::Malformed`]; a responder drops such a request without a
    /// reply.
    pub fn from_canonical_dcs_bytes(bytes: &[u8]) -> Result<Self, VkError> {
        let mut cursor = FetchCursor::new(bytes);
        cursor.field_id(1)?;
        let version = cursor.u16()?;
        if version != VK_MANIFEST_FETCH_VERSION {
            return Err(VkError::Malformed(format!(
                "VkManifestFetch version {version:#06x} != 0x0001"
            )));
        }
        cursor.field_id(2)?;
        let network_id = cursor.u32()?;
        cursor.field_id(3)?;
        let mission_id = cursor.array32()?;
        cursor.field_id(4)?;
        let wanted_vk_root = match cursor.u8()? {
            0x00 => None,
            0x01 => Some(cursor.array32()?),
            other => {
                return Err(VkError::Malformed(format!(
                    "invalid wanted_vk_root option tag {other:#04x}"
                )));
            }
        };
        cursor.finish()?;
        Ok(Self {
            version,
            network_id,
            mission_id,
            wanted_vk_root,
        })
    }

    /// Build the directed DGP carrier for this request (RFC-0854p-b §3):
    /// object type `0x000A`, `MISSION` domain, `FLAG_DIRECTED`, `ttl_hops = 1`.
    ///
    /// The returned `GossipObject` carries zeroed `signature`; the caller
    /// signs it (Class B) before sending it to one directly connected peer.
    pub fn to_gossip_object(
        &self,
        origin_gateway: [u8; 32],
        logical_timestamp: u64,
    ) -> Result<GossipObject, VkError> {
        let payload = self.to_canonical_dcs_bytes()?;
        Ok(build_directed_object(
            GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH,
            self.network_id,
            self.mission_id,
            origin_gateway,
            logical_timestamp,
            &payload,
        ))
    }
}

fn build_directed_object(
    object_type: u16,
    network_id: u32,
    mission_id: [u8; 32],
    origin_gateway: [u8; 32],
    logical_timestamp: u64,
    payload: &[u8],
) -> GossipObject {
    let mut object = GossipObject {
        object_type,
        object_hash: [0u8; 32],
        object_size: payload.len() as u32,
        domain_id: GossipDomainId::new(network_id, mission_id, GossipScope::MISSION),
        logical_timestamp,
        origin_gateway,
        ttl_hops: 1,
        propagation_flags: FLAG_DIRECTED,
        payload_root: *blake3::hash(payload).as_bytes(),
        signature: [0u8; 64],
    };
    object.object_hash = object.derive_object_hash();
    object
}

/// Build the directed reply carrier for a manifest reply (RFC-0854p-b §3):
/// an ordinary `VkManifest = 0x0009` object in the `MISSION` domain with
/// `FLAG_DIRECTED` and `ttl_hops = 1`, to be sent on the requesting peer link
/// and not gossiped.
pub fn build_manifest_reply_gossip_object(
    manifest_bytes: &[u8],
    network_id: u32,
    mission_id: [u8; 32],
    origin_gateway: [u8; 32],
    logical_timestamp: u64,
) -> GossipObject {
    build_directed_object(
        GOSSIP_OBJECT_TYPE_VK_MANIFEST,
        network_id,
        mission_id,
        origin_gateway,
        logical_timestamp,
        manifest_bytes,
    )
}

/// Validate a received `VkManifestFetch` carrier and decode its payload.
///
/// Refuses as malformed when the object type is not `0x000A`, `FLAG_DIRECTED`
/// is absent, `ttl_hops != 1`, the domain is not the request's `MISSION`
/// domain, the payload binding (`object_size`, `payload_root`, `object_hash`)
/// fails, or the request bytes are malformed or unsupported-version.
pub fn validate_fetch_gossip_object(
    object: &GossipObject,
    payload: &[u8],
) -> Result<VkManifestFetch, VkError> {
    if object.object_type != GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH {
        return Err(VkError::Malformed(format!(
            "object type {:#06x} is not VkManifestFetch",
            object.object_type
        )));
    }
    if !object.has_flag(FLAG_DIRECTED) {
        return Err(VkError::Malformed(
            "VkManifestFetch object lacks FLAG_DIRECTED".into(),
        ));
    }
    if object.ttl_hops != 1 {
        return Err(VkError::Malformed(format!(
            "VkManifestFetch ttl_hops {} != 1",
            object.ttl_hops
        )));
    }
    if object.domain_id.scope != GossipScope::MISSION {
        return Err(VkError::Malformed(
            "VkManifestFetch is not in the MISSION domain".into(),
        ));
    }
    if object.object_size as usize != payload.len() {
        return Err(VkError::Malformed(
            "GossipObject object_size differs from payload length".into(),
        ));
    }
    if object.payload_root != *blake3::hash(payload).as_bytes() {
        return Err(VkError::Malformed(
            "GossipObject payload_root does not match the payload".into(),
        ));
    }
    if !object.verify_hash() {
        return Err(VkError::Malformed(
            "GossipObject object_hash does not verify".into(),
        ));
    }
    let request = VkManifestFetch::from_canonical_dcs_bytes(payload)?;
    if request.network_id != object.domain_id.network_id
        || request.mission_id != object.domain_id.mission_id
    {
        return Err(VkError::Malformed(
            "VkManifestFetch mission context differs from its domain".into(),
        ));
    }
    Ok(request)
}

/// Responder-side obligations for `VkManifestFetch` (RFC-0854p-b §3, §7):
/// carrier validation, the served-mission gate, at most one retained
/// manifest per received request, and a configured per-peer-link reply limit
/// keyed to the receiving link (never to the payload's advisory
/// `origin_gateway`).
#[derive(Debug, Clone)]
pub struct VkFetchResponder {
    max_replies_per_peer_link: u16,
    window: Duration,
    reply_times: BTreeMap<[u8; 32], Vec<Instant>>,
    /// Bounded record of the first neighbour each request `object_hash` was
    /// received from, so a copy from a second neighbour is dropped as
    /// malformed per RFC-0854p-b §3.
    seen_request_sources: BTreeMap<[u8; 32], [u8; 32]>,
    seen_order: VecDeque<[u8; 32]>,
}

/// Maximum request identities remembered for multi-neighbour detection.
const MAX_SEEN_REQUEST_SOURCES: usize = 4096;

impl VkFetchResponder {
    /// Configure the per-peer-link manifest reply limit per local rate window.
    /// Both the limit and the window's bound must be usable (limit >= 1).
    pub fn new(
        max_replies_per_peer_link: u16,
        window: Duration,
    ) -> Result<Self, VkFetchConfigError> {
        if max_replies_per_peer_link == 0 {
            return Err(VkFetchConfigError::InvalidBound(
                "per-peer-link reply limit",
            ));
        }
        if window.is_zero() {
            return Err(VkFetchConfigError::InvalidBound("reply rate window"));
        }
        Ok(Self {
            max_replies_per_peer_link,
            window,
            reply_times: BTreeMap::new(),
            seen_request_sources: BTreeMap::new(),
            seen_order: VecDeque::new(),
        })
    }

    fn prune(&mut self, now: Instant) {
        let window = self.window;
        self.reply_times.retain(|_, times| {
            times.retain(|t| now.checked_duration_since(*t).is_some_and(|d| d < window));
            !times.is_empty()
        });
    }

    /// Handle one received `VkManifestFetch` carrier on `link_peer` and
    /// return the retained manifest's canonical bytes to send as a directed
    /// reply on that same link, or `None` when the request is dropped or has
    /// no matching retained manifest.
    ///
    /// `required_format` is the served mission's provisioned authority format
    /// (format `0x0001` or `0x0002`), used for §3's duplicate-root narrowing.
    pub fn handle_request(
        &mut self,
        now: Instant,
        link_peer: [u8; 32],
        store: &VkRetentionStore,
        object: &GossipObject,
        payload: &[u8],
        required_format: Option<u16>,
    ) -> Option<Vec<u8>> {
        let request = validate_fetch_gossip_object(object, payload).ok()?;
        // A copy received from more than one neighbour is malformed (§3).
        match self.seen_request_sources.get(&object.object_hash) {
            Some(first_peer) if *first_peer != link_peer => return None,
            Some(_) => {}
            None => {
                while self.seen_order.len() >= MAX_SEEN_REQUEST_SOURCES {
                    if let Some(old) = self.seen_order.pop_front() {
                        self.seen_request_sources.remove(&old);
                    }
                }
                self.seen_request_sources
                    .insert(object.object_hash, link_peer);
                self.seen_order.push_back(object.object_hash);
            }
        }
        if !store.is_served(request.network_id, &request.mission_id) {
            return None;
        }
        self.prune(now);
        let used = self
            .reply_times
            .get(&link_peer)
            .map_or(0, |times| times.len());
        if used >= self.max_replies_per_peer_link as usize {
            return None;
        }
        let answer = store.serve_request(&request, required_format)?;
        self.reply_times.entry(link_peer).or_default().push(now);
        Some(answer)
    }
}

struct FetchCursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> FetchCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], VkError> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or_else(|| VkError::Malformed("DCS offset overflow".into()))?;
        if end > self.data.len() {
            return Err(VkError::Malformed("truncated VkManifestFetch".into()));
        }
        let out = &self.data[self.offset..end];
        self.offset = end;
        Ok(out)
    }

    fn field_id(&mut self, expected: u32) -> Result<(), VkError> {
        let bytes = self.take(4)?;
        let id = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != expected {
            return Err(VkError::Malformed(format!(
                "DCS field {id} where {expected} was expected"
            )));
        }
        Ok(())
    }

    fn u8(&mut self) -> Result<u8, VkError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, VkError> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, VkError> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn array32(&mut self) -> Result<[u8; 32], VkError> {
        let bytes = self.take(32)?;
        let mut out = [0u8; 32];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    fn finish(&self) -> Result<(), VkError> {
        if self.offset != self.data.len() {
            return Err(VkError::Malformed("trailing VkManifestFetch bytes".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn fetch_request_vectors() {
        let some = VkManifestFetch {
            version: 0x0001,
            network_id: 1,
            mission_id: [0x11; 32],
            wanted_vk_root: Some([0x55; 32]),
        };
        let bytes = some.to_canonical_dcs_bytes().unwrap();
        assert_eq!(bytes.len(), 87);
        assert_eq!(
            hex_string(&bytes),
            "000000010001000000020000000100000003111111111111111111111111111111111111111111111111111111111111111100000004015555555555555555555555555555555555555555555555555555555555555555"
        );
        assert_eq!(
            hex_string(blake3::hash(&bytes).as_bytes()),
            "dd207a2043e89539012e44106d3faf3a57e890bf4bb950f1303b7b3519504542"
        );
        assert_eq!(
            VkManifestFetch::from_canonical_dcs_bytes(&bytes).unwrap(),
            some
        );

        let none = VkManifestFetch {
            wanted_vk_root: None,
            ..some.clone()
        };
        let bytes = none.to_canonical_dcs_bytes().unwrap();
        assert_eq!(bytes.len(), 55);
        assert_eq!(
            hex_string(&bytes),
            "00000001000100000002000000010000000311111111111111111111111111111111111111111111111111111111111111110000000400"
        );
        assert_eq!(
            hex_string(blake3::hash(&bytes).as_bytes()),
            "18d346c0c26639fc265f78a33e25c1b2b66c28c38dabb55e5aaf45ff973bd398"
        );
        assert_eq!(
            VkManifestFetch::from_canonical_dcs_bytes(&bytes).unwrap(),
            none
        );
    }

    #[test]
    fn fetch_request_refusals() {
        let base = VkManifestFetch {
            version: 0x0001,
            network_id: 1,
            mission_id: [0x11; 32],
            wanted_vk_root: None,
        };
        let bytes = base.to_canonical_dcs_bytes().unwrap();

        // Unsupported version.
        let mut wrong_version = bytes.clone();
        wrong_version[4..6].copy_from_slice(&2u16.to_be_bytes());
        assert!(matches!(
            VkManifestFetch::from_canonical_dcs_bytes(&wrong_version),
            Err(VkError::Malformed(_))
        ));

        // Wrong field id.
        let mut wrong_id = bytes.clone();
        wrong_id[0..4].copy_from_slice(&9u32.to_be_bytes());
        assert!(matches!(
            VkManifestFetch::from_canonical_dcs_bytes(&wrong_id),
            Err(VkError::Malformed(_))
        ));

        // Trailing byte.
        let mut trailing = bytes.clone();
        trailing.push(0x00);
        assert!(matches!(
            VkManifestFetch::from_canonical_dcs_bytes(&trailing),
            Err(VkError::Malformed(_))
        ));

        // Invalid Option tag.
        let mut wrong_tag = bytes.clone();
        wrong_tag[54] = 0x02;
        assert!(matches!(
            VkManifestFetch::from_canonical_dcs_bytes(&wrong_tag),
            Err(VkError::Malformed(_))
        ));

        // Truncated.
        assert!(matches!(
            VkManifestFetch::from_canonical_dcs_bytes(&bytes[..54]),
            Err(VkError::Malformed(_))
        ));
    }
}

#[cfg(test)]
mod carrier_and_responder_tests {
    use super::*;
    use crate::dot::pce::vk::AcceptedVkManifest;
    use crate::dot::pce::vk_retention::{VkRetentionStore, MAX_RETAINED_WINDOW_BYTES};

    fn manifest_bytes(epoch: u64) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&0x0001u16.to_be_bytes());
        out.extend_from_slice(&epoch.to_be_bytes());
        out
    }

    fn request() -> VkManifestFetch {
        VkManifestFetch {
            version: VK_MANIFEST_FETCH_VERSION,
            network_id: 1,
            mission_id: [0x11; 32],
            wanted_vk_root: Some([0x55; 32]),
        }
    }

    #[test]
    fn fetch_carrier_round_trip_and_refusals() {
        let req = request();
        let payload = req.to_canonical_dcs_bytes().unwrap();
        let object = req.to_gossip_object([0x77; 32], 42).unwrap();
        assert_eq!(object.object_type, GOSSIP_OBJECT_TYPE_VK_MANIFEST_FETCH);
        assert_eq!(object.propagation_flags, FLAG_DIRECTED);
        assert_eq!(object.ttl_hops, 1);
        assert_eq!(object.domain_id.scope, GossipScope::MISSION);
        assert!(object.verify_hash());
        assert_eq!(
            validate_fetch_gossip_object(&object, &payload).unwrap(),
            req
        );

        let mut wrong_ttl = object.clone();
        wrong_ttl.ttl_hops = 0;
        assert!(validate_fetch_gossip_object(&wrong_ttl, &payload).is_err());
        let mut no_directed = object.clone();
        no_directed.propagation_flags = 0;
        assert!(validate_fetch_gossip_object(&no_directed, &payload).is_err());
        let mut global = object.clone();
        global.domain_id.scope = GossipScope::GLOBAL;
        assert!(validate_fetch_gossip_object(&global, &payload).is_err());
        let mut size = object.clone();
        size.object_size += 1;
        assert!(validate_fetch_gossip_object(&size, &payload).is_err());
        let mut hash = object.clone();
        hash.object_hash[0] ^= 0xFF;
        assert!(validate_fetch_gossip_object(&hash, &payload).is_err());

        let reply =
            build_manifest_reply_gossip_object(&manifest_bytes(3), 1, [0x11; 32], [0x77; 32], 43);
        assert_eq!(reply.object_type, GOSSIP_OBJECT_TYPE_VK_MANIFEST);
        assert_eq!(reply.propagation_flags, FLAG_DIRECTED);
        assert_eq!(reply.ttl_hops, 1);
        assert_eq!(reply.domain_id.mission_id, [0x11; 32]);
        assert!(reply.verify_hash());
    }

    #[test]
    fn responder_enforces_served_gate_and_per_link_limit() {
        let mut store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        store.admit_mission(1, [0x11; 32]);
        store
            .accept_manifest(
                1,
                [0x11; 32],
                AcceptedVkManifest {
                    vk_root: [0x55; 32],
                    epoch: 3,
                },
                manifest_bytes(3),
            )
            .unwrap();

        let req = request();
        let payload = req.to_canonical_dcs_bytes().unwrap();
        let object = req.to_gossip_object([0x77; 32], 42).unwrap();
        let mut responder = VkFetchResponder::new(1, Duration::from_secs(10)).unwrap();
        let now = Instant::now();

        // First request on link A is answered.
        assert_eq!(
            responder.handle_request(now, [0xAA; 32], &store, &object, &payload, Some(0x0001)),
            Some(manifest_bytes(3))
        );
        // Second request on the same link within the window is dropped.
        assert!(responder
            .handle_request(now, [0xAA; 32], &store, &object, &payload, Some(0x0001))
            .is_none());
        // Another link has its own reply budget (keyed to the receiving link,
        // not payload origin_gateway); each request is a fresh GossipObject.
        let object_b = req.to_gossip_object([0x77; 32], 43).unwrap();
        assert!(responder
            .handle_request(now, [0xBB; 32], &store, &object_b, &payload, Some(0x0001))
            .is_some());
        // After the window the first link can be answered again.
        let object_a2 = req.to_gossip_object([0x77; 32], 44).unwrap();
        assert!(responder
            .handle_request(
                now + Duration::from_secs(11),
                [0xAA; 32],
                &store,
                &object_a2,
                &payload,
                Some(0x0001)
            )
            .is_some());
        // A copy of the same request received from another neighbour is
        // dropped as malformed even when that link has reply budget.
        assert!(responder
            .handle_request(
                now + Duration::from_secs(11),
                [0xCC; 32],
                &store,
                &object_a2,
                &payload,
                Some(0x0001)
            )
            .is_none());

        // Non-served mission is never answered.
        let mut other_store = VkRetentionStore::new(1, MAX_RETAINED_WINDOW_BYTES).unwrap();
        other_store
            .accept_manifest(
                1,
                [0x11; 32],
                AcceptedVkManifest {
                    vk_root: [0x55; 32],
                    epoch: 3,
                },
                manifest_bytes(3),
            )
            .unwrap();
        let object_other = req.to_gossip_object([0x77; 32], 45).unwrap();
        assert!(responder
            .handle_request(
                now,
                [0xDD; 32],
                &other_store,
                &object_other,
                &payload,
                Some(0x0001)
            )
            .is_none());

        // Malformed request payload is dropped without a reply.
        let mut malformed = payload.clone();
        malformed[54] = 0x02;
        assert!(responder
            .handle_request(now, [0xDD; 32], &store, &object, &malformed, Some(0x0001))
            .is_none());
    }
}
