//! Route revocation (RFC-0856 §14)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::drs::domain::RouteDomain;
use crate::drs::error::DrsError;
use crate::drs::route::DeterministicRoute;

/// Revocation protocol version encoded in the signing preimage.
pub const REVOCATION_VERSION: u8 = 1;
/// Domain-separation label for revocation signatures.
pub const REVOCATION_SIGN_LABEL: &[u8] = b"octo:drs:revocation-sign:v1";

/// A gateway's signed revocation of routes in one domain (RFC-0856 §14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct RouteRevocation {
    /// Revocation format version; MUST be 1
    pub version: u8,
    /// Gateway issuing the revocation
    pub gateway_id: [u8; 32],
    /// Domain the revocation applies to
    pub domain: RouteDomain,
    /// Route ids to revoke, strictly ascending; empty revokes all routes of
    /// `gateway_id` in `domain` with `route_epoch <= revocation_epoch`
    pub route_ids: Vec<[u8; 32]>,
    /// Epoch of this revocation; non-decreasing per `(gateway_id, domain)`
    pub revocation_epoch: u64,
    /// RFC-0009 AlgorithmId bytes naming the signature algorithm
    pub signing_algorithm: [u8; 16],
    /// Signature over `to_signing_bytes()`; DCS bytes encoding
    #[serde(with = "serde_bytes")]
    pub signature: Vec<u8>,
}

impl RouteRevocation {
    /// Canonical signing bytes: label || version || gateway_id || domain ||
    /// u32_be(route_ids.len()) || route_ids || revocation_epoch ||
    /// signing_algorithm (RFC-0856 §14.2).
    pub fn to_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(REVOCATION_SIGN_LABEL);
        buf.push(self.version);
        buf.extend_from_slice(&self.gateway_id);
        self.domain.encode(&mut buf);
        buf.extend_from_slice(&(self.route_ids.len() as u32).to_be_bytes());
        for id in &self.route_ids {
            buf.extend_from_slice(id);
        }
        buf.extend_from_slice(&self.revocation_epoch.to_be_bytes());
        buf.extend_from_slice(&self.signing_algorithm);
        buf
    }

    /// Verify the revocation signature under `public_key` and `algorithm`.
    pub fn verify_signature(&self, algorithm: &octo_ident::AlgorithmId, public_key: &[u8]) -> bool {
        self.validate_signature(algorithm, public_key).is_ok()
    }

    /// Verify the revocation signature, naming the failed condition on
    /// refusal (RFC-0856 §14.2, §19).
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
        .map_err(|error| crate::drs::route::map_dispatch_error(error, self.signing_algorithm))
    }

    /// Validate the structural invariants of a revocation (RFC-0856 §14.1).
    pub fn validate_structure(&self) -> Result<(), DrsError> {
        self.domain.validate()?;
        if self.version != REVOCATION_VERSION {
            return Err(DrsError::InvalidRevocation {
                reason: format!("unsupported revocation version {}", self.version),
            });
        }
        for pair in self.route_ids.windows(2) {
            if pair[0] >= pair[1] {
                return Err(DrsError::InvalidRevocation {
                    reason: "route_ids must be strictly ascending and unique".into(),
                });
            }
        }
        Ok(())
    }

    /// Whether this revocation covers `route` (domain and gateway bound).
    ///
    /// An empty `route_ids` list revokes every route of `gateway_id` in
    /// `domain` with `route_epoch <= revocation_epoch`. A non-empty list
    /// revokes each named `route_id` permanently, regardless of its epoch.
    pub fn revokes(&self, route: &DeterministicRoute) -> bool {
        if route.domain != self.domain || route.source_gateway != self.gateway_id {
            return false;
        }
        if self.route_ids.is_empty() {
            route.route_epoch <= self.revocation_epoch
        } else {
            // Linear membership: `revokes` is a boolean predicate and may be
            // called before `validate_structure`, where the list is not
            // guaranteed sorted.
            self.route_ids.contains(&route.route_id)
        }
    }
}

/// One gateway/domain's accumulated revocation state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RevocationRecord {
    /// Greatest accepted `revocation_epoch`
    pub max_epoch: u64,
    /// Highest epoch through which every route is revoked (`None` if none)
    pub all_through_epoch: Option<u64>,
    /// Explicitly revoked route ids (permanent)
    pub revoked_ids: BTreeSet<[u8; 32]>,
}

/// Deterministic revocation state for all `(gateway_id, domain)` pairs
/// (RFC-0856 §14.3).
///
/// Applying a revocation with an epoch lower than the record's `max_epoch` is
/// refused as stale. Equal epochs are merged by union. An explicit id revokes
/// that route permanently; an empty list advances `all_through_epoch` to the
/// revocation epoch so routes with `route_epoch <= that` epoch are revoked and
/// later epochs are not.
#[derive(Debug, Clone, Default)]
pub struct RevocationRegistry {
    records: BTreeMap<([u8; 32], RouteDomain), RevocationRecord>,
}

impl RevocationRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Merge a structurally valid revocation into the registry.
    ///
    /// Returns `Ok(true)` if the record changed, `Ok(false)` if it was an
    /// identical replay. A stale epoch refuses `InvalidRevocation`.
    ///
    /// This is the post-verification merge step; receipt processing MUST go
    /// through [`crate::drs::apply_revocation`], which verifies the signature
    /// and receiving domain first (RFC-0856 §14.3).
    pub(crate) fn apply_verified(
        &mut self,
        revocation: &RouteRevocation,
    ) -> Result<bool, DrsError> {
        revocation.validate_structure()?;
        let key = (revocation.gateway_id, revocation.domain);
        let record = self.records.entry(key).or_default();
        if revocation.revocation_epoch < record.max_epoch {
            return Err(DrsError::InvalidRevocation {
                reason: format!(
                    "stale revocation epoch {} < accepted {}",
                    revocation.revocation_epoch, record.max_epoch
                ),
            });
        }
        let mut changed = false;
        if revocation.revocation_epoch > record.max_epoch {
            record.max_epoch = revocation.revocation_epoch;
            changed = true;
        }
        if revocation.route_ids.is_empty() {
            let next = record
                .all_through_epoch
                .map_or(revocation.revocation_epoch, |e| {
                    e.max(revocation.revocation_epoch)
                });
            if Some(next) != record.all_through_epoch {
                record.all_through_epoch = Some(next);
                changed = true;
            }
        } else {
            for id in &revocation.route_ids {
                if record.revoked_ids.insert(*id) {
                    changed = true;
                }
            }
        }
        Ok(changed)
    }

    /// Whether `route` is revoked at the registry's current state.
    pub fn is_revoked(&self, route: &DeterministicRoute) -> bool {
        let Some(record) = self.records.get(&(route.source_gateway, route.domain)) else {
            return false;
        };
        if let Some(through) = record.all_through_epoch {
            if route.route_epoch <= through {
                return true;
            }
        }
        record.revoked_ids.contains(&route.route_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::route::{compute_transport_vector_root, RouteHop, TransportVector};

    fn route(domain: RouteDomain, epoch: u64) -> DeterministicRoute {
        let hop = RouteHop {
            hop_index: 0,
            gateway_id: [0x02; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 1,
                censorship_score: 1,
                cost_class: 1,
            },
        };
        let hops = vec![hop];
        let mut r = DeterministicRoute {
            route_id: [0u8; 32],
            domain,
            source_gateway: [0x01; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 0,
            trust_epoch: 0,
            bandwidth_class: 0,
            latency_class: 0,
            censorship_resistance_class: 0,
            route_cost: 0,
            route_epoch: epoch,
            valid_until_epoch: 0,
            signing_algorithm: [0u8; 16],
            signature: vec![],
        };
        r.transport_vector_root = compute_transport_vector_root(&r.hops);
        r.route_id = r.compute_route_id();
        r
    }

    fn revocation(ids: Vec<[u8; 32]>, epoch: u64) -> RouteRevocation {
        RouteRevocation {
            version: 1,
            gateway_id: [0x01; 32],
            domain: RouteDomain::global(1),
            route_ids: ids,
            revocation_epoch: epoch,
            signing_algorithm: *octo_algo_ed25519::ed25519_algorithm_id().as_bytes(),
            signature: vec![0u8; 64],
        }
    }

    #[test]
    fn test_revocation_validate_sorted_unique() {
        assert!(revocation(vec![], 1).validate_structure().is_ok());
        assert!(revocation(vec![[0x01; 32], [0x02; 32]], 1)
            .validate_structure()
            .is_ok());
        assert!(revocation(vec![[0x02; 32], [0x01; 32]], 1)
            .validate_structure()
            .is_err());
        assert!(revocation(vec![[0x01; 32], [0x01; 32]], 1)
            .validate_structure()
            .is_err());
        let mut bad = revocation(vec![], 1);
        bad.version = 2;
        assert!(bad.validate_structure().is_err());
    }

    #[test]
    fn test_revocation_binds_domain_and_gateway() {
        let domain = RouteDomain::global(1);
        let r = route(domain, 5);
        let rev_all = revocation(vec![], 5);
        assert!(rev_all.revokes(&r));
        assert!(!revocation(vec![], 4).revokes(&r));

        let mission_route = route(RouteDomain::mission(1, [0xAA; 32]), 5);
        assert!(!rev_all.revokes(&mission_route));

        let mut other = revocation(vec![], 5);
        other.gateway_id = [0x09; 32];
        assert!(!other.revokes(&r));
    }

    #[test]
    fn test_revocation_route_id_list() {
        let domain = RouteDomain::global(1);
        let r = route(domain, 5);
        assert!(revocation(vec![r.route_id], 5).revokes(&r));
        // An explicit route id is revoked permanently, regardless of epoch.
        assert!(revocation(vec![r.route_id], 1).revokes(&r));
        assert!(!revocation(vec![[0xEE; 32]], 5).revokes(&r));
    }

    #[test]
    fn test_revokes_finds_id_in_unsorted_list() {
        let domain = RouteDomain::global(1);
        let r = route(domain, 5);
        let unsorted = revocation(vec![[0x02; 32], r.route_id, [0x01; 32]], 5);
        assert!(unsorted.validate_structure().is_err());
        assert!(unsorted.revokes(&r));
    }

    #[test]
    fn test_revocation_registry_epoch_and_union() {
        let domain = RouteDomain::global(1);
        let r5 = route(domain, 5);
        let r6 = route(domain, 6);
        let mut registry = RevocationRegistry::new();
        let rev5 = revocation(vec![], 5);
        assert!(registry.apply_verified(&rev5).unwrap());
        assert!(!registry.apply_verified(&rev5).unwrap());
        assert!(registry.is_revoked(&r5));
        assert!(!registry.is_revoked(&r6));

        let rev6 = revocation(vec![r6.route_id], 6);
        assert!(registry.apply_verified(&rev6).unwrap());
        assert!(registry.is_revoked(&r6));

        // A stale epoch is refused and does not change state.
        let stale = revocation(vec![], 4);
        assert!(matches!(
            registry.apply_verified(&stale),
            Err(DrsError::InvalidRevocation { .. })
        ));
        assert!(registry.is_revoked(&r5));

        // A different domain is unaffected.
        let mission_route = route(RouteDomain::mission(1, [0xAA; 32]), 5);
        assert!(!registry.is_revoked(&mission_route));
    }

    #[test]
    fn test_revocation_signing_bytes_and_algorithm_check() {
        let rev = revocation(vec![[0x01; 32]], 5);
        let b1 = rev.to_signing_bytes();
        let mut rev2 = rev.clone();
        rev2.signature = vec![0xFF; 64];
        assert_eq!(b1, rev2.to_signing_bytes());
        assert!(!rev.verify_signature(
            &octo_ident::AlgorithmId::from_bytes([0x77; 16]),
            &[0x42; 32]
        ));
        assert!(!rev.verify_signature(&octo_algo_ed25519::ed25519_algorithm_id(), &[0x42; 32]));
        assert!(matches!(
            rev.validate_signature(
                &octo_ident::AlgorithmId::from_bytes([0x77; 16]),
                &[0x42; 32]
            ),
            Err(DrsError::UnsupportedAlgorithm { .. })
        ));
        assert!(matches!(
            rev.validate_signature(&octo_algo_ed25519::ed25519_algorithm_id(), &[0x42; 32]),
            Err(DrsError::SignatureVerificationFailed)
        ));
    }
}
