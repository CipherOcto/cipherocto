use std::collections::BTreeMap;

use super::provider::{ProviderCapacity, RouterNodeId};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CapacityGossipPayload {
    pub sender_id: RouterNodeId,
    pub timestamp: u64,
    pub capacities: Vec<ProviderCapacity>,
    pub known_peers: Vec<RouterNodeId>,
    pub hmac: [u8; 32],
}

pub struct GossipCache {
    inner: std::sync::RwLock<GossipCacheInner>,
}

struct GossipCacheInner {
    entries: BTreeMap<RouterNodeId, Vec<ProviderCapacity>>,
    last_updated: BTreeMap<RouterNodeId, u64>,
}

/// Staleness threshold in seconds. Entries older than this are evicted
/// from the gossip cache. Default: 30s (3 × default gossip_interval).
const STALENESS_THRESHOLD: u64 = 30;

/// The most senders the cache holds.
///
/// `snapshot` only ever **filtered** by staleness, so the map grew with
/// every attacker-chosen `sender_id` and nothing ever removed an entry.
pub const MAX_GOSSIP_ENTRIES: usize = 128;

impl Default for GossipCache {
    fn default() -> Self {
        Self::new()
    }
}

impl GossipCache {
    pub fn new() -> Self {
        Self {
            inner: std::sync::RwLock::new(GossipCacheInner {
                entries: BTreeMap::new(),
                last_updated: BTreeMap::new(),
            }),
        }
    }

    pub fn merge(&self, sender_id: RouterNodeId, capacities: Vec<ProviderCapacity>) {
        self.merge_at(sender_id, capacities, monotonic_now());
    }

    /// Merge with an explicit clock second, so the prune and the cap are
    /// testable without sleeping.
    pub fn merge_at(
        &self,
        sender_id: RouterNodeId,
        capacities: Vec<ProviderCapacity>,
        now_secs: u64,
    ) {
        let mut inner = self.inner.write().unwrap();
        inner.entries.insert(sender_id, capacities);
        inner.last_updated.insert(sender_id, now_secs);

        // Prune first: an entry nobody reads any more must not count
        // against the cap, or a quiet cache would refuse fresh senders.
        let stale: Vec<RouterNodeId> = inner
            .last_updated
            .iter()
            .filter(|(_, t)| now_secs.saturating_sub(**t) > STALENESS_THRESHOLD)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            inner.entries.remove(&id);
            inner.last_updated.remove(&id);
        }

        // Then cap: oldest-first eviction, the same policy `PeerCache::try_add`
        // uses for its discovered peers.
        while inner.entries.len() > MAX_GOSSIP_ENTRIES {
            let Some(oldest) = inner
                .last_updated
                .iter()
                .min_by_key(|(_, t)| **t)
                .map(|(id, _)| *id)
            else {
                break;
            };
            inner.entries.remove(&oldest);
            inner.last_updated.remove(&oldest);
        }
    }

    /// How many senders the cache holds, stale or not.
    pub fn len(&self) -> usize {
        self.inner.read().unwrap().entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn snapshot(&self) -> Vec<(RouterNodeId, Vec<ProviderCapacity>)> {
        let now = monotonic_now();
        let inner = self.inner.read().unwrap();
        inner
            .entries
            .iter()
            .filter(|(id, _)| {
                inner
                    .last_updated
                    .get(id)
                    .map(|t| now.saturating_sub(*t) <= STALENESS_THRESHOLD)
                    .unwrap_or(false)
            })
            .map(|(id, caps)| (*id, caps.clone()))
            .collect()
    }
}

use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Returns seconds elapsed since the first call in this process.
/// This is used for staleness comparisons and is wall-clock based
/// (not a monotonic counter), so `STALENESS_THRESHOLD` of 30 means
/// 30 real seconds.
pub fn monotonic_now() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_secs()
}

#[cfg(test)]
mod tests {
    use super::super::provider::{ModelPricing, ProviderHealth, ProviderId};
    use super::*;

    fn test_capacity(name: &str, remaining: u64) -> ProviderCapacity {
        ProviderCapacity {
            provider_id: ProviderId([1u8; 32]),
            provider_name: name.into(),
            router_node_id: RouterNodeId([0u8; 32]),
            models: vec!["gpt-4o".into()],
            requests_remaining: remaining,
            pricing: vec![ModelPricing {
                model: "gpt-4o".into(),
                price_per_1k_tokens: 3,
            }],
            status: ProviderHealth::Healthy,
            latency_ms: 200,
            success_rate_bps: 9500,
            last_updated: 0,
        }
    }

    #[test]
    fn gossip_payload_roundtrip() {
        let payload = CapacityGossipPayload {
            sender_id: RouterNodeId([1u8; 32]),
            timestamp: 100,
            capacities: vec![test_capacity("openai", 50)],
            known_peers: vec![RouterNodeId([2u8; 32]), RouterNodeId([3u8; 32])],
            hmac: [42u8; 32],
        };
        let encoded = bincode::serialize(&payload).unwrap();
        let decoded: CapacityGossipPayload = bincode::deserialize(&encoded).unwrap();
        assert_eq!(decoded.sender_id, RouterNodeId([1u8; 32]));
        assert_eq!(decoded.timestamp, 100);
        assert_eq!(decoded.capacities.len(), 1);
        assert_eq!(decoded.known_peers.len(), 2);
        assert_eq!(decoded.hmac, [42u8; 32]);
    }

    #[test]
    fn gossip_cache_merge_and_snapshot() {
        let cache = GossipCache::new();
        let sender = RouterNodeId([1u8; 32]);
        let caps = vec![test_capacity("openai", 50)];
        cache.merge(sender, caps.clone());
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].0, sender);
        assert_eq!(snap[0].1[0].requests_remaining, 50);
    }

    #[test]
    fn gossip_cache_snapshot_returns_fresh_entries() {
        let cache = GossipCache::new();
        let sender = RouterNodeId([1u8; 32]);
        cache.merge(sender, vec![]);
        // Freshly merged entries should always appear in snapshot
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].0, sender);
    }

    #[test]
    fn gossip_cache_snapshot_empty_when_no_merges() {
        let cache = GossipCache::new();
        let snap = cache.snapshot();
        assert!(snap.is_empty());
    }

    #[test]
    fn gossip_cache_merge_overwrite() {
        let cache = GossipCache::new();
        let sender = RouterNodeId([1u8; 32]);
        cache.merge(sender, vec![test_capacity("openai", 100)]);
        cache.merge(sender, vec![test_capacity("openai", 10)]);
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].1[0].requests_remaining, 10);
    }

    #[test]
    fn gossip_cache_multi_sender() {
        let cache = GossipCache::new();
        let a = RouterNodeId([1u8; 32]);
        let b = RouterNodeId([2u8; 32]);
        let c = RouterNodeId([3u8; 32]);
        cache.merge(a, vec![test_capacity("openai", 50)]);
        cache.merge(b, vec![test_capacity("anthropic", 30)]);
        cache.merge(c, vec![test_capacity("google", 20)]);
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 3);
        let names: Vec<_> = snap
            .iter()
            .map(|(_, caps)| caps[0].provider_name.as_str())
            .collect();
        assert!(names.contains(&"openai"));
        assert!(names.contains(&"anthropic"));
        assert!(names.contains(&"google"));
    }

    /// AC7 — a stale entry is removed, not merely filtered out of `snapshot`.
    #[test]
    fn merge_prunes_entries_past_the_staleness_threshold() {
        let cache = GossipCache::new();
        let old = RouterNodeId([1u8; 32]);
        let new = RouterNodeId([2u8; 32]);
        cache.merge_at(old, vec![], 100);
        assert_eq!(cache.len(), 1);

        // Well past STALENESS_THRESHOLD (30s).
        cache.merge_at(new, vec![], 200);

        assert_eq!(cache.len(), 1, "the stale entry must be removed, not kept");
        let snap = cache.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].0, new);
    }

    /// AC7 — attacker-chosen sender ids cannot grow the cache past the cap.
    #[test]
    fn merge_caps_the_entry_count_under_attacker_chosen_sender_ids() {
        let cache = GossipCache::new();
        for i in 0..(MAX_GOSSIP_ENTRIES as u64 + 200) {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&i.to_le_bytes());
            cache.merge_at(RouterNodeId(id), vec![], 1_000);
        }

        assert_eq!(cache.len(), MAX_GOSSIP_ENTRIES);
    }

    /// AC7 — the cap evicts oldest-first, so the newest senders survive.
    #[test]
    fn merge_evicts_the_oldest_sender_at_the_cap() {
        let cache = GossipCache::new();
        let oldest = RouterNodeId([1u8; 32]);
        cache.merge_at(oldest, vec![], 1_000);
        for i in 0..(MAX_GOSSIP_ENTRIES as u64) {
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&(i + 2).to_le_bytes());
            cache.merge_at(RouterNodeId(id), vec![], 1_000);
        }

        assert_eq!(cache.len(), MAX_GOSSIP_ENTRIES);
        let snap = cache.snapshot();
        assert!(
            !snap.iter().any(|(id, _)| *id == oldest),
            "the oldest sender must be the one evicted"
        );
    }
}
