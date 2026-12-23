//! Route cache with deterministic eviction (RFC-0856 §15)

use std::collections::BTreeMap;

use crate::drs::admission::AdmittedRoute;
use crate::drs::error::DrsError;
use crate::drs::route::DeterministicRoute;

/// Cached route entry (RFC-0856 §15.1).
#[derive(Debug, Clone)]
pub struct RouteCacheEntry {
    /// The cached route object
    pub route: DeterministicRoute,
    /// Score computed with the weights active when this route was cached
    pub route_score: u64,
    /// Epoch when this route was first inserted
    pub first_seen_epoch: u64,
    /// Epoch when this route was last accessed or revalidated
    pub last_accessed_epoch: u64,
}

/// Deterministic route cache using ordered maps (RFC-0856 §15.2).
///
/// The eviction order is the total order
/// `(route_score ASC, last_accessed_epoch ASC, route_cost DESC, route_id ASC)`:
/// the first entry is evicted. The final `route_id` tie-break makes the order
/// total for any two distinct entries.
#[derive(Debug, Clone)]
pub struct RouteCache {
    by_id: BTreeMap<[u8; 32], RouteCacheEntry>,
    by_score: BTreeMap<(u64, u64, u64, [u8; 32]), [u8; 32]>,
    max_entries: u32,
}

fn eviction_key(
    route_score: u64,
    last_accessed_epoch: u64,
    route_cost: u64,
    route_id: [u8; 32],
) -> (u64, u64, u64, [u8; 32]) {
    (
        route_score,
        last_accessed_epoch,
        u64::MAX - route_cost,
        route_id,
    )
}

impl RouteCache {
    pub fn new(max_entries: u32) -> Self {
        Self {
            by_id: BTreeMap::new(),
            by_score: BTreeMap::new(),
            max_entries,
        }
    }

    /// Insert or update a route. Returns `Ok(true)` if the route is new,
    /// `Ok(false)` if an existing entry was updated.
    ///
    /// When full, the worst entry is selected by the total eviction order. A
    /// new route is refused `CacheFull` when its full eviction key is strictly
    /// less than the current worst key; otherwise the worst entry is evicted.
    /// A zero-capacity cache refuses every insertion.
    ///
    /// The route is structurally validated before insertion. Full admission
    /// (signature, domain, freshness, expiry, trust, revocation, mission
    /// policy) is performed by [`crate::drs::admit_route`]; callers outside
    /// `#[cfg(test)]` insert the returned [`AdmittedRoute`] via
    /// [`Self::insert_admitted`].
    pub fn insert(
        &mut self,
        route: DeterministicRoute,
        route_score: u64,
        current_epoch: u64,
    ) -> Result<bool, DrsError> {
        if self.max_entries == 0 {
            return Err(DrsError::CacheFull { max_entries: 0 });
        }
        route.validate_structure()?;
        let route_id = route.route_id;

        if let Some(old) = self.by_id.get(&route_id) {
            let old_key = eviction_key(
                old.route_score,
                old.last_accessed_epoch,
                old.route.route_cost,
                route_id,
            );
            self.by_score.remove(&old_key);
            let first_seen = old.first_seen_epoch;
            let entry = RouteCacheEntry {
                route,
                route_score,
                first_seen_epoch: first_seen,
                last_accessed_epoch: current_epoch,
            };
            let key = eviction_key(route_score, current_epoch, entry.route.route_cost, route_id);
            self.by_score.insert(key, route_id);
            self.by_id.insert(route_id, entry);
            return Ok(false);
        }

        let new_key = eviction_key(route_score, current_epoch, route.route_cost, route_id);
        if self.by_id.len() >= self.max_entries as usize {
            if let Some((evicted_key, _)) = self.by_score.iter().next() {
                if new_key < *evicted_key {
                    return Err(DrsError::CacheFull {
                        max_entries: self.max_entries,
                    });
                }
            }
            self.evict_worst();
        }

        let entry = RouteCacheEntry {
            route,
            route_score,
            first_seen_epoch: current_epoch,
            last_accessed_epoch: current_epoch,
        };
        self.by_score.insert(new_key, route_id);
        self.by_id.insert(route_id, entry);
        Ok(true)
    }

    /// Insert a route that has passed the full admission pipeline (RFC-0856 §8.3).
    pub fn insert_admitted(
        &mut self,
        admitted: AdmittedRoute,
        route_score: u64,
        current_epoch: u64,
    ) -> Result<bool, DrsError> {
        self.insert(admitted.into_route(), route_score, current_epoch)
    }

    /// Look up a route by id and update `last_accessed_epoch`.
    ///
    /// An entry expired at `current_epoch` is removed and reported as absent
    /// (RFC-0856 §15.1).
    pub fn get(&mut self, route_id: &[u8; 32], current_epoch: u64) -> Option<&RouteCacheEntry> {
        let expired = self
            .by_id
            .get(route_id)
            .is_some_and(|entry| entry.route.is_expired(current_epoch));
        if expired {
            self.remove(route_id);
            return None;
        }
        if let Some(entry) = self.by_id.get_mut(route_id) {
            let old_key = eviction_key(
                entry.route_score,
                entry.last_accessed_epoch,
                entry.route.route_cost,
                *route_id,
            );
            self.by_score.remove(&old_key);
            entry.last_accessed_epoch = current_epoch;
            let new_key = eviction_key(
                entry.route_score,
                current_epoch,
                entry.route.route_cost,
                *route_id,
            );
            self.by_score.insert(new_key, *route_id);
            Some(self.by_id.get(route_id).unwrap())
        } else {
            None
        }
    }

    /// Look up a route by id and update `last_accessed_epoch`, refusing a
    /// missing entry with `DrsError::RouteNotFound` (RFC-0856 §19).
    pub fn require(
        &mut self,
        route_id: &[u8; 32],
        current_epoch: u64,
    ) -> Result<&RouteCacheEntry, DrsError> {
        self.get(route_id, current_epoch)
            .ok_or(DrsError::RouteNotFound {
                route_id: *route_id,
            })
    }

    /// Remove a route. Returns true if it existed.
    pub fn remove(&mut self, route_id: &[u8; 32]) -> bool {
        if let Some(entry) = self.by_id.remove(route_id) {
            let key = eviction_key(
                entry.route_score,
                entry.last_accessed_epoch,
                entry.route.route_cost,
                *route_id,
            );
            self.by_score.remove(&key);
            true
        } else {
            false
        }
    }

    /// Evict the worst-scoring route by the total eviction order.
    fn evict_worst(&mut self) {
        if let Some((key, route_id)) = self.by_score.iter().next() {
            let key = *key;
            let route_id = *route_id;
            self.by_score.remove(&key);
            self.by_id.remove(&route_id);
        }
    }

    /// Remove routes that are expired at `current_epoch` or older than
    /// `max_age` epochs since first insertion. Returns the count removed.
    pub fn evict_expired(&mut self, current_epoch: u64, max_age: u64) -> usize {
        let before = self.by_id.len();
        let expired: Vec<[u8; 32]> = self
            .by_id
            .iter()
            .filter(|(_, entry)| {
                entry.route.is_expired(current_epoch)
                    || current_epoch.saturating_sub(entry.first_seen_epoch) > max_age
            })
            .map(|(id, _)| *id)
            .collect();

        for id in expired {
            if let Some(entry) = self.by_id.remove(&id) {
                let key = eviction_key(
                    entry.route_score,
                    entry.last_accessed_epoch,
                    entry.route.route_cost,
                    id,
                );
                self.by_score.remove(&key);
            }
        }
        before - self.by_id.len()
    }

    /// Number of cached routes.
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drs::domain::RouteDomain;
    use crate::drs::route::{compute_transport_vector_root, RouteHop, TransportVector};

    fn make_route(id: u8, epoch: u64) -> DeterministicRoute {
        let hops = vec![RouteHop {
            hop_index: 0,
            gateway_id: [0x02; 32],
            transport: TransportVector {
                transport_type: 1,
                transport_class: 1,
                reliability_score: 1,
                censorship_score: 1,
                cost_class: 1,
            },
        }];
        let mut route = DeterministicRoute {
            route_id: [0u8; 32],
            domain: RouteDomain::global(1),
            source_gateway: [id; 32],
            destination_gateway: [0x02; 32],
            hop_count: 1,
            hops,
            transport_vector_root: [0u8; 32],
            trust_score: 0,
            trust_epoch: 0,
            bandwidth_class: 0,
            latency_class: 0,
            censorship_resistance_class: 0,
            route_cost: 1000,
            route_epoch: epoch,
            valid_until_epoch: 0,
            signing_algorithm: [0u8; 16],
            signature: vec![],
        };
        route.transport_vector_root = compute_transport_vector_root(&route.hops);
        route.route_id = route.compute_route_id();
        route
    }

    #[test]
    fn test_zero_capacity_cache_refuses_every_insert() {
        let mut cache = RouteCache::new(0);
        let r = make_route(1, 100);
        assert!(matches!(
            cache.insert(r, 5000, 100),
            Err(DrsError::CacheFull { max_entries: 0 })
        ));
        assert!(cache.is_empty());
    }

    #[test]
    fn test_cache_insert_rejects_invalid_structure() {
        let mut cache = RouteCache::new(100);
        let mut r = make_route(1, 100);
        r.route_id = [0xFFu8; 32];
        assert!(cache.insert(r, 5000, 100).is_err());
        assert!(cache.is_empty());
    }

    #[test]
    fn test_zero_capacity_cache_refuses_invalid_route_as_full() {
        let mut cache = RouteCache::new(0);
        let mut r = make_route(1, 100);
        r.route_id = [0xFFu8; 32];
        assert!(matches!(
            cache.insert(r, 5000, 100),
            Err(DrsError::CacheFull { max_entries: 0 })
        ));
        assert!(cache.is_empty());
    }

    #[test]
    fn test_cache_get_refuses_and_removes_expired_entry() {
        let mut cache = RouteCache::new(100);
        let mut r = make_route(1, 100);
        r.valid_until_epoch = 200;
        r.route_id = r.compute_route_id();
        let id = r.route_id;
        cache.insert(r, 5000, 100).unwrap();
        assert!(cache.get(&id, 200).is_some());
        assert!(cache.get(&id, 201).is_none());
        assert!(cache.is_empty());
    }

    #[test]
    fn test_cache_require_reports_missing_route() {
        let mut cache = RouteCache::new(100);
        let missing = [0x55u8; 32];
        assert!(matches!(
            cache.require(&missing, 100),
            Err(DrsError::RouteNotFound { route_id }) if route_id == missing
        ));
    }

    #[test]
    fn test_cache_insert_and_get() {
        let mut cache = RouteCache::new(100);
        let r = make_route(1, 100);
        let id = r.route_id;
        cache.insert(r, 5000, 100).unwrap();
        assert!(cache.get(&id, 100).is_some());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn test_cache_update() {
        let mut cache = RouteCache::new(100);
        let r1 = make_route(1, 100);
        let id = r1.route_id;
        assert!(cache.insert(r1.clone(), 5000, 100).unwrap());
        let mut r2 = make_route(1, 200);
        r2.route_epoch = 200;
        r2.route_id = r2.compute_route_id();
        let id2 = r2.route_id;
        cache.insert(r2, 8000, 200).unwrap();
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get(&id, 200).unwrap().route_score, 5000);
        assert_eq!(cache.get(&id2, 200).unwrap().route_score, 8000);
    }

    #[test]
    fn test_cache_remove() {
        let mut cache = RouteCache::new(100);
        let r = make_route(1, 100);
        let id = r.route_id;
        cache.insert(r, 5000, 100).unwrap();
        assert!(cache.remove(&id));
        assert!(!cache.remove(&id));
        assert!(cache.is_empty());
    }

    #[test]
    fn test_cache_evict_worst() {
        let mut cache = RouteCache::new(2);
        let r1 = make_route(1, 100);
        let r2 = make_route(2, 100);
        let r3 = make_route(3, 100);
        let (id1, id2, id3) = (r1.route_id, r2.route_id, r3.route_id);
        cache.insert(r1, 5000, 100).unwrap();
        cache.insert(r2, 8000, 100).unwrap();
        cache.insert(r3, 6000, 100).unwrap();
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&id1, 100).is_none());
        assert!(cache.get(&id2, 100).is_some());
        assert!(cache.get(&id3, 100).is_some());
    }

    #[test]
    fn test_cache_evict_reject_worse() {
        let mut cache = RouteCache::new(2);
        cache.insert(make_route(1, 100), 5000, 100).unwrap();
        cache.insert(make_route(2, 100), 8000, 100).unwrap();
        let result = cache.insert(make_route(3, 100), 3000, 100);
        assert!(result.is_err());
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn test_cache_evict_expired() {
        let mut cache = RouteCache::new(100);
        let r1 = make_route(1, 100);
        let r2 = make_route(2, 100);
        let (id1, id2) = (r1.route_id, r2.route_id);
        cache.insert(r1, 5000, 100).unwrap();
        cache.insert(r2, 6000, 400).unwrap();
        let evicted = cache.evict_expired(500, 150);
        assert_eq!(evicted, 1);
        assert!(cache.get(&id1, 500).is_none());
        assert!(cache.get(&id2, 500).is_some());
    }

    #[test]
    fn test_cache_reject_tie_worse_by_full_key() {
        let mut cache = RouteCache::new(1);
        cache.insert(make_route(1, 100), 5000, 100).unwrap();

        // Same score and access epoch, higher cost => worse key => refused.
        let mut worse = make_route(2, 100);
        worse.route_cost = 2000;
        worse.route_id = worse.compute_route_id();
        assert!(matches!(
            cache.insert(worse, 5000, 100),
            Err(DrsError::CacheFull { .. })
        ));

        // Same score and access epoch, lower cost => better key => replaces.
        let mut better = make_route(3, 100);
        better.route_cost = 500;
        better.route_id = better.compute_route_id();
        assert!(cache.insert(better, 5000, 100).unwrap());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn test_cache_evict_route_valid_until_expiry() {
        let mut cache = RouteCache::new(100);
        let mut r = make_route(1, 100);
        r.valid_until_epoch = 200;
        r.route_id = r.compute_route_id();
        let id = r.route_id;
        cache.insert(r, 5000, 100).unwrap();
        // valid through epoch 200; expired at 201 even within max_age
        assert_eq!(cache.evict_expired(200, 1000), 0);
        assert_eq!(cache.evict_expired(201, 1000), 1);
        assert!(cache.get(&id, 201).is_none());
    }

    #[test]
    fn test_cache_deterministic_order_and_cost_tiebreak() {
        let mut cache = RouteCache::new(2);
        let mut r1 = make_route(1, 100);
        let mut r2 = make_route(2, 100);
        r1.route_cost = 500;
        r2.route_cost = 2000;
        r1.route_id = r1.compute_route_id();
        r2.route_id = r2.compute_route_id();
        let id1 = r1.route_id;
        let id2 = r2.route_id;
        cache.insert(r1, 5000, 100).unwrap();
        cache.insert(r2, 5000, 100).unwrap();
        // Same score and access epoch: higher cost is evicted first.
        cache.insert(make_route(3, 100), 5000, 100).unwrap();
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&id1, 100).is_some());
        assert!(cache.get(&id2, 100).is_none());
    }
}
