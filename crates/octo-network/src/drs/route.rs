//! Deterministic Route (RFC-0856 §4, §5, §7)

use serde::{Deserialize, Serialize};

use crate::drs::domain::RouteDomain;
use crate::drs::error::DrsError;

/// DRS protocol version encoded in every route-id preimage (RFC-0856 §4.2).
pub const DRS_PROTOCOL_VERSION: u8 = 1;

/// Domain-separation labels for the BLAKE3 constructions in this module.
pub const ROUTE_ID_LABEL: &[u8] = b"octo:drs:route-id:v1";
pub const ROUTE_SIGN_LABEL: &[u8] = b"octo:drs:route-sign:v1";
pub const TRANSPORT_LEAF_LABEL: &[u8] = b"octo:drs:transport-leaf:v1";
pub const TRANSPORT_NODE_LABEL: &[u8] = b"octo:drs:transport-node:v1";
pub const TRANSPORT_EMPTY_LABEL: &[u8] = b"octo:drs:transport-empty:v1";

/// Maximum hops in a DRS route and in the RFC-0858 onion route (§3.4).
pub const MAX_HOPS: u16 = 8;

/// Default admission replay window in epochs (RFC-0856 §8.4).
pub const DEFAULT_REPLAY_WINDOW: u64 = 1_000;

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Map an algorithm-dispatch failure to its named DRS refusal (RFC-0856 §4.3, §19).
///
/// `Unknown` and `Bootstrap` are distinct: an unknown or mismatched algorithm
/// is `UnsupportedAlgorithm`, a registry bootstrap failure is
/// `AlgorithmUnavailable`, and a rejected signature is
/// `SignatureVerificationFailed`.
pub(crate) fn map_dispatch_error(
    error: octo_algo_ed25519::DispatchError,
    algorithm: [u8; 16],
) -> DrsError {
    match error {
        octo_algo_ed25519::DispatchError::Unknown(_) => {
            DrsError::UnsupportedAlgorithm { algorithm }
        }
        octo_algo_ed25519::DispatchError::Bootstrap(_) => {
            DrsError::AlgorithmUnavailable { algorithm }
        }
        octo_algo_ed25519::DispatchError::Signature(_) => DrsError::SignatureVerificationFailed,
    }
}

/// One transport carrier chosen for one hop (RFC-0856 §5.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct TransportVector {
    /// Transport / platform type (RFC-0850 platform table)
    pub transport_type: u16,
    /// Transport class
    pub transport_class: u16,
    /// Reliability score (0..=1_000_000)
    pub reliability_score: u32,
    /// Censorship-resistance score (0..=1_000_000)
    pub censorship_score: u32,
    /// Cost class (micro OCTO-B per byte)
    pub cost_class: u32,
}

impl TransportVector {
    fn encode(&self, out: &mut Vec<u8>) {
        push_u16(out, self.transport_type);
        push_u16(out, self.transport_class);
        push_u32(out, self.reliability_score);
        push_u32(out, self.censorship_score);
        push_u32(out, self.cost_class);
    }
}

/// One ordered hop of a route, with its transport vector (RFC-0856 §4.1, §5.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct RouteHop {
    /// Zero-based position of this hop in the route
    pub hop_index: u16,
    /// Gateway serving this hop
    pub gateway_id: [u8; 32],
    /// Transport chosen for this hop
    pub transport: TransportVector,
}

impl RouteHop {
    fn encode(&self, out: &mut Vec<u8>) {
        push_u16(out, self.hop_index);
        out.extend_from_slice(&self.gateway_id);
        self.transport.encode(out);
    }
}

/// Deterministic route — the canonical route object (RFC-0856 §4.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct DeterministicRoute {
    /// Globally unique route identifier, derived by §4.2
    pub route_id: [u8; 32],
    /// Domain the route belongs to (§3)
    pub domain: RouteDomain,
    /// Source gateway identifier
    pub source_gateway: [u8; 32],
    /// Destination gateway identifier
    pub destination_gateway: [u8; 32],
    /// Number of hops in `hops` (1..=8; equal to `hops.len()`)
    pub hop_count: u16,
    /// Ordered hop list; hop 0 is the next hop, the last hop is the destination
    pub hops: Vec<RouteHop>,
    /// Merkle root of the ordered hop transport vectors (§5.3)
    pub transport_vector_root: [u8; 32],
    /// Normalized RFC-0860 RelayScore composite of the advertising gateway (§9)
    pub trust_score: u64,
    /// Trust-state epoch the trust score is normalized from (§9.2)
    pub trust_epoch: u64,
    /// Bandwidth class (0..=65535)
    pub bandwidth_class: u16,
    /// Latency class (0..=65535)
    pub latency_class: u16,
    /// Censorship resistance class (0..=65535)
    pub censorship_resistance_class: u16,
    /// Total route cost (micro OCTO-B)
    pub route_cost: u64,
    /// Route epoch (consensus-derived)
    pub route_epoch: u64,
    /// Route validity expiry epoch; 0 means no expiry (§15.2)
    pub valid_until_epoch: u64,
    /// RFC-0009 AlgorithmId bytes (16 bytes) naming the signature algorithm
    pub signing_algorithm: [u8; 16],
    /// Signature over `to_signing_bytes()`; DCS bytes encoding
    #[serde(with = "serde_bytes")]
    pub signature: Vec<u8>,
}

/// Encode the ordered hop list: u32_be count then each hop in index order.
fn encode_hops(out: &mut Vec<u8>, hops: &[RouteHop]) {
    push_u32(out, hops.len() as u32);
    for hop in hops {
        hop.encode(out);
    }
}

/// Compute the transport-vector Merkle root for an ordered hop list.
///
/// Leaf `i` is BLAKE3-256(`octo:drs:transport-leaf:v1` || DCS(RouteHop_i));
/// an internal node is BLAKE3-256(`octo:drs:transport-node:v1` || left ||
/// right); an odd node is promoted unchanged; an empty list hashes
/// `octo:drs:transport-empty:v1`.
pub fn compute_transport_vector_root(hops: &[RouteHop]) -> [u8; 32] {
    if hops.is_empty() {
        let mut hasher = blake3::Hasher::new();
        hasher.update(TRANSPORT_EMPTY_LABEL);
        return *hasher.finalize().as_bytes();
    }
    let mut level: Vec<[u8; 32]> = hops
        .iter()
        .map(|hop| {
            let mut hasher = blake3::Hasher::new();
            hasher.update(TRANSPORT_LEAF_LABEL);
            let mut buf = Vec::new();
            hop.encode(&mut buf);
            hasher.update(&buf);
            *hasher.finalize().as_bytes()
        })
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i < level.len() {
            if i + 1 == level.len() {
                next.push(level[i]);
                i += 1;
            } else {
                let mut hasher = blake3::Hasher::new();
                hasher.update(TRANSPORT_NODE_LABEL);
                hasher.update(&level[i]);
                hasher.update(&level[i + 1]);
                next.push(*hasher.finalize().as_bytes());
                i += 2;
            }
        }
        level = next;
    }
    level[0]
}

impl DeterministicRoute {
    /// `route_id` preimage payload (RFC-0856 §4.2).
    fn route_id_input(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.push(DRS_PROTOCOL_VERSION);
        self.domain.encode(&mut buf);
        buf.extend_from_slice(&self.source_gateway);
        buf.extend_from_slice(&self.destination_gateway);
        push_u16(&mut buf, self.hop_count);
        encode_hops(&mut buf, &self.hops);
        buf.extend_from_slice(&self.transport_vector_root);
        push_u64(&mut buf, self.trust_score);
        push_u64(&mut buf, self.trust_epoch);
        push_u16(&mut buf, self.bandwidth_class);
        push_u16(&mut buf, self.latency_class);
        push_u16(&mut buf, self.censorship_resistance_class);
        push_u64(&mut buf, self.route_cost);
        push_u64(&mut buf, self.route_epoch);
        push_u64(&mut buf, self.valid_until_epoch);
        buf.extend_from_slice(&self.signing_algorithm);
        buf
    }

    /// Derive the route identifier (RFC-0856 §4.2).
    ///
    /// `route_id = BLAKE3-256("octo:drs:route-id:v1" || route_id_input)`.
    pub fn compute_route_id(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(ROUTE_ID_LABEL);
        hasher.update(&self.route_id_input());
        *hasher.finalize().as_bytes()
    }

    /// Canonical signing bytes (RFC-0856 §4.3): the signing label followed by
    /// DCS fields in declared order, excluding `signature` and including the
    /// derived `route_id`.
    pub fn to_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(ROUTE_SIGN_LABEL);
        buf.extend_from_slice(&self.route_id);
        self.domain.encode(&mut buf);
        buf.extend_from_slice(&self.source_gateway);
        buf.extend_from_slice(&self.destination_gateway);
        push_u16(&mut buf, self.hop_count);
        encode_hops(&mut buf, &self.hops);
        buf.extend_from_slice(&self.transport_vector_root);
        push_u64(&mut buf, self.trust_score);
        push_u64(&mut buf, self.trust_epoch);
        push_u16(&mut buf, self.bandwidth_class);
        push_u16(&mut buf, self.latency_class);
        push_u16(&mut buf, self.censorship_resistance_class);
        push_u64(&mut buf, self.route_cost);
        push_u64(&mut buf, self.route_epoch);
        push_u64(&mut buf, self.valid_until_epoch);
        buf.extend_from_slice(&self.signing_algorithm);
        buf
    }

    /// Verify the signature under `public_key` with the named `algorithm`.
    ///
    /// The supplied algorithm MUST equal `signing_algorithm` (RFC-0856 §4.3).
    pub fn verify_signature(&self, algorithm: &octo_ident::AlgorithmId, public_key: &[u8]) -> bool {
        self.validate_signature(algorithm, public_key).is_ok()
    }

    /// Verify the signature, naming the failed condition on refusal
    /// (RFC-0856 §4.3, §19).
    ///
    /// A supplied algorithm that differs from `signing_algorithm`, or a
    /// `signing_algorithm` with no registered implementation, yields
    /// `UnsupportedAlgorithm`; a rejected signature yields
    /// `SignatureVerificationFailed`.
    pub fn validate_signature(
        &self,
        algorithm: &octo_ident::AlgorithmId,
        public_key: &[u8],
    ) -> Result<(), DrsError> {
        if algorithm.as_bytes() != &self.signing_algorithm {
            return Err(DrsError::UnsupportedAlgorithm {
                algorithm: self.signing_algorithm,
            });
        }
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            public_key,
            &self.to_signing_bytes(),
            &self.signature,
        )
        .map_err(|error| map_dispatch_error(error, self.signing_algorithm))
    }

    /// Refuse an expired route with `RouteExpired` (RFC-0856 §8.3, §19).
    pub fn check_not_expired(&self, current_epoch: u64) -> Result<(), DrsError> {
        if self.is_expired(current_epoch) {
            return Err(DrsError::RouteExpired);
        }
        Ok(())
    }

    /// Check whether the route is expired at `current_epoch` (RFC-0856 §15.2).
    ///
    /// `valid_until_epoch == 0` means no expiry; otherwise the route is valid
    /// through `valid_until_epoch` and expired when `valid_until_epoch < current_epoch`.
    pub fn is_expired(&self, current_epoch: u64) -> bool {
        self.valid_until_epoch != 0 && self.valid_until_epoch < current_epoch
    }

    /// Validate the structural invariants of a route (RFC-0856 §4.4).
    pub fn validate_structure(&self) -> Result<(), DrsError> {
        self.domain.validate()?;
        let count = self.hops.len();
        if count == 0 || count > MAX_HOPS as usize {
            return Err(DrsError::InvalidRoute {
                field: format!("hop count {count} outside 1..={MAX_HOPS}"),
            });
        }
        if self.hop_count as usize != count {
            return Err(DrsError::InvalidRoute {
                field: format!("hop_count {} != hops.len() {}", self.hop_count, count),
            });
        }
        for (i, hop) in self.hops.iter().enumerate() {
            if hop.hop_index as usize != i {
                return Err(DrsError::InvalidRoute {
                    field: format!("hop_index {} at position {i}", hop.hop_index),
                });
            }
            if hop.transport.reliability_score > 1_000_000
                || hop.transport.censorship_score > 1_000_000
            {
                return Err(DrsError::InvalidRoute {
                    field: format!("transport score out of range at hop {i}"),
                });
            }
        }
        if self.hops[count - 1].gateway_id != self.destination_gateway {
            return Err(DrsError::InvalidRoute {
                field: "last hop gateway_id is not destination_gateway".into(),
            });
        }
        if self.trust_score > 1_000_000 {
            return Err(DrsError::InvalidRoute {
                field: format!("trust_score {} exceeds 1_000_000", self.trust_score),
            });
        }
        if self.valid_until_epoch != 0 && self.valid_until_epoch < self.route_epoch {
            return Err(DrsError::InvalidRoute {
                field: format!(
                    "valid_until_epoch {} precedes route_epoch {}",
                    self.valid_until_epoch, self.route_epoch
                ),
            });
        }
        let expected_root = compute_transport_vector_root(&self.hops);
        if self.transport_vector_root != expected_root {
            return Err(DrsError::InvalidRoute {
                field: "transport_vector_root does not match hops".into(),
            });
        }
        let expected_id = self.compute_route_id();
        if self.route_id != expected_id {
            return Err(DrsError::InvalidRoute {
                field: "route_id does not match route content".into(),
            });
        }
        Ok(())
    }
}

/// Compare two routes in canonical best-first order (RFC-0856 §7.1).
///
/// Order: `route_score` descending, then `route_epoch` descending, then
/// `route_id` ascending. `Ordering::Less` means `a` sorts before `b`.
pub fn compare_routes(
    a: &DeterministicRoute,
    b: &DeterministicRoute,
    score_a: u64,
    score_b: u64,
) -> std::cmp::Ordering {
    score_b
        .cmp(&score_a)
        .then_with(|| b.route_epoch.cmp(&a.route_epoch))
        .then_with(|| a.route_id.cmp(&b.route_id))
}

/// Return the best route of a scored candidate set under §7.1.
pub fn select_best_route<'a>(
    routes: &'a [(&'a DeterministicRoute, u64)],
) -> Option<&'a DeterministicRoute> {
    routes
        .iter()
        .min_by(|a, b| compare_routes(a.0, b.0, a.1, b.1))
        .map(|(route, _)| *route)
}

/// Replay-admission guard (RFC-0856 §8.4).
///
/// A route is fresh iff `route_epoch <= current_epoch` and
/// `current_epoch - route_epoch <= window`. The guard retains accepted route
/// ids for `window` epochs after their `route_epoch`; an admission is refused
/// when the route is not fresh or when the same `route_id` is admitted twice.
/// The accepted-set is not persisted by this type.
#[derive(Debug, Clone)]
pub struct ReplayGuard {
    window: u64,
    accepted: std::collections::BTreeMap<[u8; 32], u64>,
}

impl ReplayGuard {
    pub fn new(window: u64) -> Self {
        Self {
            window,
            accepted: std::collections::BTreeMap::new(),
        }
    }

    pub fn window(&self) -> u64 {
        self.window
    }

    fn prune(&mut self, current_epoch: u64) {
        self.accepted
            .retain(|_, route_epoch| current_epoch.saturating_sub(*route_epoch) <= self.window);
    }

    /// Check freshness and replay without committing `route` to the accepted
    /// set (RFC-0856 §8.3 step 4, §8.4). Aged accepted entries are pruned.
    pub fn check(
        &mut self,
        route: &DeterministicRoute,
        current_epoch: u64,
    ) -> Result<(), DrsError> {
        self.prune(current_epoch);
        if route.route_epoch > current_epoch
            || current_epoch.saturating_sub(route.route_epoch) > self.window
        {
            return Err(DrsError::RouteNotFresh {
                route_epoch: route.route_epoch,
                current_epoch,
            });
        }
        if self.accepted.contains_key(&route.route_id) {
            return Err(DrsError::ReplayDetected {
                route_id: route.route_id,
            });
        }
        Ok(())
    }

    /// Record an admitted route in the accepted set (RFC-0856 §8.4).
    ///
    /// The composed admission pipeline calls this only after every §8.3 step
    /// has passed, so a route refused at a later step never burns its id.
    pub(crate) fn commit(&mut self, route: &DeterministicRoute) {
        self.accepted.insert(route.route_id, route.route_epoch);
    }

    /// Standalone check-and-commit convenience for a route that has already
    /// passed the other admission steps; full admission uses
    /// [`crate::drs::admit_route`].
    pub fn admit(
        &mut self,
        route: &DeterministicRoute,
        current_epoch: u64,
    ) -> Result<(), DrsError> {
        self.check(route, current_epoch)?;
        self.commit(route);
        Ok(())
    }

    /// Number of retained accepted route ids.
    pub fn len(&self) -> usize {
        self.accepted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.accepted.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_hop(index: u16, gateway: u8, transport_type: u16) -> RouteHop {
        RouteHop {
            hop_index: index,
            gateway_id: [gateway; 32],
            transport: TransportVector {
                transport_type,
                transport_class: 1,
                reliability_score: 900_000,
                censorship_score: 800_000,
                cost_class: 100,
            },
        }
    }

    fn make_route(id_byte: u8, epoch: u64) -> DeterministicRoute {
        let hops = vec![sample_hop(0, 0x03, 1), sample_hop(1, 0x02, 2)];
        let root = compute_transport_vector_root(&hops);
        let mut route = DeterministicRoute {
            route_id: [0u8; 32],
            domain: RouteDomain::global(1),
            source_gateway: [id_byte; 32],
            destination_gateway: [0x02; 32],
            hop_count: hops.len() as u16,
            hops,
            transport_vector_root: root,
            trust_score: 500_000,
            trust_epoch: 100,
            bandwidth_class: 100,
            latency_class: 50,
            censorship_resistance_class: 200,
            route_cost: 1000,
            route_epoch: epoch,
            valid_until_epoch: 0,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: vec![0u8; 64],
        };
        route.route_id = route.compute_route_id();
        route
    }

    #[test]
    fn test_route_id_deterministic() {
        let r = make_route(1, 100);
        assert_eq!(r.compute_route_id(), r.route_id);
        let mut r2 = r.clone();
        r2.route_epoch = 200;
        assert_ne!(r.compute_route_id(), r2.compute_route_id());
        let mut r3 = r.clone();
        r3.valid_until_epoch = 50;
        assert_ne!(r.compute_route_id(), r3.compute_route_id());
        let mut r4 = r.clone();
        r4.hops[1].gateway_id = [0x04; 32];
        r4.destination_gateway = [0x04; 32];
        r4.transport_vector_root = compute_transport_vector_root(&r4.hops);
        assert_ne!(r.compute_route_id(), r4.compute_route_id());
    }

    #[test]
    fn test_route_id_binds_signing_algorithm() {
        let r = make_route(1, 100);
        let mut r2 = r.clone();
        r2.signing_algorithm = [0x99; 16];
        assert_ne!(r.compute_route_id(), r2.compute_route_id());
    }

    #[test]
    fn test_route_id_binds_domain() {
        let r = make_route(1, 100);
        let mut mission = r.clone();
        mission.domain = RouteDomain::mission(1, [0xAA; 32]);
        assert_ne!(r.compute_route_id(), mission.compute_route_id());
    }

    #[test]
    fn test_to_signing_bytes_excludes_signature_and_includes_algorithm() {
        let mut r = make_route(1, 100);
        let b1 = r.to_signing_bytes();
        r.signature = vec![0xFF; 64];
        assert_eq!(b1, r.to_signing_bytes());
        let mut r2 = r.clone();
        r2.signing_algorithm = [0x99; 16];
        assert_ne!(b1, r2.to_signing_bytes());
    }

    #[test]
    fn test_verify_signature_rejects_mismatched_algorithm() {
        let r = make_route(1, 100);
        let other = octo_ident::AlgorithmId::from_bytes([0x77; 16]);
        assert!(!r.verify_signature(&other, &[0x42; 32]));
    }

    #[test]
    fn test_verify_signature_invalid_key() {
        let r = make_route(1, 100);
        assert!(!r.verify_signature(&octo_algo_ed25519::ed25519_algorithm_id(), &[0x42; 32]));
    }

    #[test]
    fn test_compare_routes_order() {
        let a = make_route(1, 10);
        let b = make_route(2, 10);
        let c = make_route(3, 11);
        let d = make_route(4, 9);

        // Higher score first.
        assert_eq!(compare_routes(&d, &a, 200, 100), std::cmp::Ordering::Less);
        // Same score: higher epoch first.
        assert_eq!(compare_routes(&c, &a, 100, 100), std::cmp::Ordering::Less);
        // Same score and epoch: lower route_id first.
        let mut a_low = a.clone();
        a_low.route_id = [0x01; 32];
        let mut b_high = b.clone();
        b_high.route_id = [0x02; 32];
        assert_eq!(
            compare_routes(&a_low, &b_high, 100, 100),
            std::cmp::Ordering::Less
        );
        let candidates = [(&a, 100), (&b, 100), (&c, 100), (&d, 200)];
        let best = select_best_route(&candidates);
        assert_eq!(best.unwrap().route_id, d.route_id);
    }

    #[test]
    fn test_validate_structure_isolates_transport_root_mismatch() {
        let mut r = make_route(1, 100);
        r.transport_vector_root[0] ^= 1;
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(
            matches!(err, DrsError::InvalidRoute { ref field } if field.contains("transport_vector_root"))
        );
        let mut bad_id = make_route(1, 100);
        bad_id.route_id[0] ^= 1;
        let err = bad_id.validate_structure().unwrap_err();
        assert!(matches!(err, DrsError::InvalidRoute { ref field } if field.contains("route_id")));
    }

    #[test]
    fn test_validate_structure_rejects_each_other_guard() {
        // Empty hop list.
        let mut r = make_route(1, 100);
        r.hops.clear();
        r.hop_count = 0;
        let err = r.validate_structure().unwrap_err();
        assert!(matches!(err, DrsError::InvalidRoute { ref field } if field.contains("hop count")));

        // More than eight hops.
        let mut r = make_route(1, 100);
        r.hops = (0..=8).map(|i| sample_hop(i, 0x02, 1)).collect();
        r.hop_count = r.hops.len() as u16;
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(matches!(err, DrsError::InvalidRoute { ref field } if field.contains("hop count")));

        // hop_count disagrees with hops.len().
        let mut r = make_route(1, 100);
        r.hop_count = 1;
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(matches!(err, DrsError::InvalidRoute { ref field } if field.contains("hop_count")));

        // Transport score above one million.
        let mut r = make_route(1, 100);
        r.hops[0].transport.reliability_score = 1_000_001;
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(
            matches!(err, DrsError::InvalidRoute { ref field } if field.contains("transport score"))
        );

        // Last hop is not the destination.
        let mut r = make_route(1, 100);
        r.hops[1].gateway_id = [0x05; 32];
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(matches!(err, DrsError::InvalidRoute { ref field } if field.contains("last hop")));

        // Trust score above one million.
        let mut r = make_route(1, 100);
        r.trust_score = 1_000_001;
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(
            matches!(err, DrsError::InvalidRoute { ref field } if field.contains("trust_score"))
        );

        // Expiry precedes route epoch.
        let mut r = make_route(1, 100);
        r.valid_until_epoch = 50;
        r.route_id = r.compute_route_id();
        let err = r.validate_structure().unwrap_err();
        assert!(
            matches!(err, DrsError::InvalidRoute { ref field } if field.contains("valid_until_epoch"))
        );
    }

    #[test]
    fn test_validate_structure_accepts_good_route() {
        assert!(make_route(1, 100).validate_structure().is_ok());
    }

    #[test]
    fn test_validate_structure_rejects_bad_root_and_id() {
        let mut r = make_route(1, 100);
        r.transport_vector_root[0] ^= 1;
        assert!(r.validate_structure().is_err());
        let mut r2 = make_route(1, 100);
        r2.route_id[0] ^= 1;
        assert!(r2.validate_structure().is_err());
    }

    #[test]
    fn test_validate_structure_rejects_wrong_hop_index() {
        let mut r = make_route(1, 100);
        r.hops[1].hop_index = 5;
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        assert!(r.validate_structure().is_err());
    }

    #[test]
    fn test_replay_check_does_not_commit() {
        let mut guard = ReplayGuard::new(10);
        let fresh = make_route(1, 90);
        assert!(guard.check(&fresh, 100).is_ok());
        assert_eq!(guard.len(), 0);
        guard.commit(&fresh);
        assert!(guard.check(&fresh, 100).is_err());
    }

    #[test]
    fn test_replay_guard_fresh_and_stale() {
        let mut guard = ReplayGuard::new(10);
        let fresh = make_route(1, 90);
        assert!(guard.admit(&fresh, 100).is_ok());
        assert!(matches!(
            guard.admit(&fresh, 100),
            Err(DrsError::ReplayDetected { .. })
        ));

        let stale = make_route(2, 89);
        assert!(matches!(
            guard.admit(&stale, 100),
            Err(DrsError::RouteNotFresh { .. })
        ));

        let future = make_route(3, 101);
        assert!(matches!(
            guard.admit(&future, 100),
            Err(DrsError::RouteNotFresh { .. })
        ));

        // The accepted entry ages out after the window.
        let later = make_route(4, 101);
        assert!(guard.admit(&later, 101).is_ok());
        assert_eq!(guard.len(), 1);
    }

    #[test]
    fn test_validate_signature_names_refusals() {
        let r = make_route(1, 100);
        let other = octo_ident::AlgorithmId::from_bytes([0x77; 16]);
        assert!(matches!(
            r.validate_signature(&other, &[0x42; 32]),
            Err(DrsError::UnsupportedAlgorithm { .. })
        ));
        let mut unsupported = r.clone();
        unsupported.signing_algorithm = [0x77; 16];
        assert!(matches!(
            unsupported.validate_signature(&other, &[0x42; 32]),
            Err(DrsError::UnsupportedAlgorithm { .. })
        ));
        assert!(matches!(
            r.validate_signature(&octo_algo_ed25519::ed25519_algorithm_id(), &[0x42; 32]),
            Err(DrsError::SignatureVerificationFailed)
        ));
    }

    #[test]
    fn test_check_not_expired_reports_expired() {
        let mut r = make_route(1, 100);
        assert!(r.check_not_expired(100).is_ok());
        r.valid_until_epoch = 150;
        assert!(r.check_not_expired(150).is_ok());
        assert!(matches!(
            r.check_not_expired(151),
            Err(DrsError::RouteExpired)
        ));
    }

    #[test]
    fn test_route_is_expired() {
        let mut r = make_route(1, 100);
        r.valid_until_epoch = 0;
        assert!(!r.is_expired(u64::MAX));
        r.valid_until_epoch = 200;
        assert!(!r.is_expired(200));
        assert!(r.is_expired(201));
    }

    #[test]
    fn test_dispatch_error_mapping_names_each_refusal() {
        let alg = [0xAB; 16];
        let unknown = octo_algo_ed25519::DispatchError::Unknown(
            octo_ident::AlgorithmRegistryError::UnknownAlgorithm(
                octo_ident::AlgorithmId::from_bytes([0x11; 16]),
            ),
        );
        assert!(matches!(
            map_dispatch_error(unknown, alg),
            DrsError::UnsupportedAlgorithm { algorithm } if algorithm == alg
        ));
        let bootstrap = octo_algo_ed25519::DispatchError::Bootstrap(
            octo_ident::BootstrapError::ConflictingBootstrap,
        );
        assert!(matches!(
            map_dispatch_error(bootstrap, alg),
            DrsError::AlgorithmUnavailable { algorithm } if algorithm == alg
        ));
        let signature = octo_algo_ed25519::DispatchError::Signature(
            octo_ident::SignatureError::Invalid("ed25519"),
        );
        assert!(matches!(
            map_dispatch_error(signature, alg),
            DrsError::SignatureVerificationFailed
        ));
    }
}
