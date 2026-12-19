//! Trust Registry (RFC-0860 §6)

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::score::RelayScore;

/// Trust Registry — maintains composite scores for all known gateways.
///
/// Uses BTreeMap for deterministic iteration (Class A).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrustRegistry {
    /// Map of gateway_id → current RelayScore
    pub scores: BTreeMap<[u8; 32], RelayScore>,
    /// Map of gateway_id → stake amount (OCTO-B)
    pub stakes: BTreeMap<[u8; 32], u64>,
    /// Ordered map of gateway_id → epoch of the last accepted proof
    pub last_proof_epoch: BTreeMap<[u8; 32], u64>,
    /// Ordered score history per gateway, bounded by history_depth
    pub history: BTreeMap<[u8; 32], Vec<RelayScore>>,
    /// Current epoch
    pub current_epoch: u64,
    /// Score history depth (number of epochs retained)
    pub history_depth: u32,
}

impl TrustRegistry {
    /// Create a new empty trust registry
    pub fn new(history_depth: u32) -> Self {
        Self {
            scores: BTreeMap::new(),
            stakes: BTreeMap::new(),
            last_proof_epoch: BTreeMap::new(),
            history: BTreeMap::new(),
            current_epoch: 0,
            history_depth,
        }
    }

    /// Update or insert a relay score, record its epoch as the last accepted
    /// proof epoch, and append it to the bounded per-gateway history.
    pub fn update_score(&mut self, score: RelayScore) {
        let gateway_id = score.gateway_id;
        let epoch = score.epoch;
        self.last_proof_epoch
            .entry(gateway_id)
            .and_modify(|e| *e = (*e).max(epoch))
            .or_insert(epoch);
        self.push_history(gateway_id, &score);
        self.scores.insert(gateway_id, score);
    }

    /// Record an accepted proof epoch for a gateway.
    pub fn record_proof(&mut self, gateway_id: [u8; 32], epoch: u64) {
        self.last_proof_epoch
            .entry(gateway_id)
            .and_modify(|e| *e = (*e).max(epoch))
            .or_insert(epoch);
    }

    fn push_history(&mut self, gateway_id: [u8; 32], score: &RelayScore) {
        let depth = self.history_depth as usize;
        let entry = self.history.entry(gateway_id).or_default();
        entry.push(score.clone());
        if entry.len() > depth {
            let excess = entry.len() - depth;
            entry.drain(0..excess);
        }
    }

    /// Get the last accepted proof epoch for a gateway.
    pub fn get_last_proof_epoch(&self, gateway_id: &[u8; 32]) -> Option<u64> {
        self.last_proof_epoch.get(gateway_id).copied()
    }

    /// Get the bounded score history for a gateway.
    pub fn get_history(&self, gateway_id: &[u8; 32]) -> &[RelayScore] {
        self.history
            .get(gateway_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Get relay score for a gateway
    pub fn get_score(&self, gateway_id: &[u8; 32]) -> Option<&RelayScore> {
        self.scores.get(gateway_id)
    }

    /// Set stake amount for a gateway
    pub fn set_stake(&mut self, gateway_id: [u8; 32], amount: u64) {
        self.stakes.insert(gateway_id, amount);
    }

    /// Get stake amount for a gateway
    pub fn get_stake(&self, gateway_id: &[u8; 32]) -> u64 {
        self.stakes.get(gateway_id).copied().unwrap_or(0)
    }

    /// Apply RFC-0860 §6 score decay: one step per inactive epoch since the
    /// last accepted proof, each step `score = score * 950 / 1000` with floor
    /// division and saturating arithmetic.
    ///
    /// The decay baseline is `max(last_proof_epoch, score.epoch)`: a score
    /// that was already decayed to an epoch carries that epoch in `epoch`, so
    /// calling `apply_decay` again in the same epoch is a no-op and a later
    /// epoch applies only that epoch's single step. Each decayed score records
    /// the epoch it decayed through in `score.epoch`.
    pub fn apply_decay(&mut self) {
        let mut decayed: Vec<([u8; 32], RelayScore)> = Vec::new();
        for (gateway_id, score) in self.scores.iter_mut() {
            let last_proof = self
                .last_proof_epoch
                .get(gateway_id)
                .copied()
                .unwrap_or(score.epoch);
            let baseline = last_proof.max(score.epoch);
            let inactive = self.current_epoch.saturating_sub(baseline);
            if inactive > 0 {
                let epochs = inactive.min(u32::MAX as u64) as u32;
                score.composite = RelayScore::decay_score(score.composite, epochs);
                score.epoch = self.current_epoch;
                decayed.push((*gateway_id, score.clone()));
            }
        }
        for (gateway_id, score) in decayed {
            self.push_history(gateway_id, &score);
        }
    }

    /// Get top-N gateways by composite score (deterministic ordering)
    pub fn top_gateways(&self, n: usize) -> Vec<&RelayScore> {
        let mut entries: Vec<&RelayScore> = self.scores.values().collect();
        entries.sort_by(|a, b| {
            b.composite
                .cmp(&a.composite)
                .then_with(|| a.gateway_id.cmp(&b.gateway_id))
        });
        entries.into_iter().take(n).collect()
    }

    /// Number of registered gateways
    pub fn len(&self) -> usize {
        self.scores.len()
    }

    /// Check if registry is empty
    pub fn is_empty(&self) -> bool {
        self.scores.is_empty()
    }

    /// Feed relay trust scores from this registry into a `SyncSessionManager`.
    ///
    /// For each gateway in the registry that is also a known sync peer,
    /// converts the composite `RelayScore` to a trust factor (0–10000)
    /// and calls `session.update_relay_score()`. This is the "last mile"
    /// wiring that connects PoRelay scoring to sync peer selection.
    ///
    /// Returns the number of peers whose scores were updated.
    pub fn feed_sync_session(&self, session: &octo_sync::session::SyncSessionManager) -> usize {
        let mut updated = 0;
        for (gw_id, relay_score) in &self.scores {
            let trust_factor = super::score::relay_score_to_trust_factor(relay_score);
            let peer_id = octo_sync::identity::SyncPeerId(*gw_id);
            // Only update if the peer is known to the session
            if session.peer_state(peer_id).is_some() {
                session.update_relay_score(peer_id, trust_factor);
                updated += 1;
            }
        }
        updated
    }

    /// Authoritative precedence admission gate (mission 0860a AC #10,
    /// Round 2 review C7). Returns `true` iff the gateway is admitted
    /// into the registry. PoRelay's own trust scoring says "trusted"
    /// OR "not yet seen" → provisional admission; this method then
    /// consults the canonical RFC-0968 reputation state via
    /// `coalition_query(registry_id, gateway_id)` which returns `true`
    /// iff the gateway is `CoalitionQuarantined` (RFC-0968 §13
    /// error code 0x30, amendment 50). If quarantined, admission is
    /// refused regardless of PoRelay trust score.
    ///
    /// The `coalition_query` is supplied by the caller so this method
    /// stays decoupled from the concrete store implementation
    /// (`ReputationStore::read_aggregate` in
    /// `crates/octo-reputation/src/store/` reads the canonical
    /// `reputation_aggregates` table; production wiring passes a
    /// closure that calls that method).
    ///
    /// When `coalition_query` is `None`, the admission gate accepts
    /// every gateway (PoRelay-only mode, no precedence check). This
    /// mirrors the lookup-less fallback in `start_reputation_gossip`
    /// (Round 2 review C5) — production deployments MUST supply a
    /// real `coalition_query` to get the cross-rule coherence
    /// mandated by Round 7 cross-mission-governance #6.
    pub fn admit_with<F>(&self, gateway_id: &[u8; 32], coalition_query: Option<F>) -> bool
    where
        F: Fn(&[u8; 32]) -> bool,
    {
        match coalition_query {
            Some(q) => !q(gateway_id),
            // PoRelay-only mode: no canonical cross-check; admit.
            None => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_score(id: u8, composite: u64) -> RelayScore {
        RelayScore {
            gateway_id: [id; 32],
            epoch: 1,
            forwarding_score: 0,
            availability_score: 0,
            bandwidth_score: 0,
            uptime_score: 0,
            diversity_bonus: 0,
            stake_multiplier: 1000,
            composite,
        }
    }

    #[test]
    fn test_registry_insert_and_get() {
        let mut reg = TrustRegistry::new(100);
        reg.update_score(make_score(1, 500));
        assert_eq!(reg.get_score(&[1u8; 32]).unwrap().composite, 500);
    }

    #[test]
    fn test_apply_decay_is_once_per_epoch() {
        let mut reg = TrustRegistry::new(100);
        reg.current_epoch = 2;
        let mut score = make_score(1, 1_000_000);
        score.epoch = 1;
        reg.update_score(score);

        reg.apply_decay();
        let after_epoch_2 = reg.get_score(&[1u8; 32]).unwrap().composite;
        assert_eq!(after_epoch_2, RelayScore::decay_score(1_000_000, 1));
        assert_eq!(reg.get_score(&[1u8; 32]).unwrap().epoch, 2);

        // A second call in the same epoch must not decay again.
        reg.apply_decay();
        assert_eq!(reg.get_score(&[1u8; 32]).unwrap().composite, after_epoch_2);
        assert_eq!(reg.get_history(&[1u8; 32]).len(), 2);

        // The next epoch applies exactly one more step.
        reg.current_epoch = 3;
        reg.apply_decay();
        assert_eq!(
            reg.get_score(&[1u8; 32]).unwrap().composite,
            RelayScore::decay_score(after_epoch_2, 1)
        );
        assert_eq!(reg.get_history(&[1u8; 32]).len(), 3);
    }

    #[test]
    fn test_apply_decay_uses_later_proof_epoch_over_score_epoch() {
        let mut reg = TrustRegistry::new(100);
        reg.current_epoch = 5;
        let mut score = make_score(1, 1_000_000);
        score.epoch = 1;
        reg.update_score(score);
        reg.record_proof([1u8; 32], 4);

        reg.apply_decay();
        assert_eq!(
            reg.get_score(&[1u8; 32]).unwrap().composite,
            RelayScore::decay_score(1_000_000, 1)
        );
    }

    #[test]
    fn test_registry_stake() {
        let mut reg = TrustRegistry::new(100);
        reg.set_stake([1u8; 32], 1000);
        assert_eq!(reg.get_stake(&[1u8; 32]), 1000);
        assert_eq!(reg.get_stake(&[2u8; 32]), 0);
    }

    #[test]
    fn test_registry_top_gateways() {
        let mut reg = TrustRegistry::new(100);
        reg.update_score(make_score(1, 500));
        reg.update_score(make_score(2, 900));
        reg.update_score(make_score(3, 700));

        let top = reg.top_gateways(2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].gateway_id, [2u8; 32]);
        assert_eq!(top[1].gateway_id, [3u8; 32]);
    }

    #[test]
    fn test_registry_deterministic_ordering() {
        let mut reg = TrustRegistry::new(100);
        reg.update_score(make_score(1, 500));
        reg.update_score(make_score(2, 500));

        let top = reg.top_gateways(10);
        assert_eq!(top[0].gateway_id, [1u8; 32]); // lower ID wins tiebreak
        assert_eq!(top[1].gateway_id, [2u8; 32]);
    }

    #[test]
    fn test_registry_len() {
        let mut reg = TrustRegistry::new(100);
        assert!(reg.is_empty());
        reg.update_score(make_score(1, 500));
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn test_feed_sync_session_updates_known_peers() {
        use octo_sync::config::{SyncConfig, SyncRole};
        use octo_sync::session::SyncSessionManager;
        use octo_sync::test_util::MockAdapter;
        use std::sync::Arc;

        let mut mission_id = [0u8; 32];
        mission_id[0] = 0xAB;
        let node_id = [0x01u8; 32];

        let config = SyncConfig::new(mission_id, SyncRole::Replicator, vec![0x02; 32]);
        let adapter: Arc<dyn octo_sync::adapter::DatabaseSyncAdapter> =
            Arc::new(MockAdapter::new(mission_id, node_id));
        let session = SyncSessionManager::new(adapter, config, &[0x42u8; 32]).unwrap();

        // Subscribe two peers
        let peer_a = octo_sync::identity::SyncPeerId([0x10u8; 32]);
        let peer_b = octo_sync::identity::SyncPeerId([0x20u8; 32]);
        let peer_c = octo_sync::identity::SyncPeerId([0x30u8; 32]);
        session.subscribe_peer(peer_a).unwrap();
        session.subscribe_peer(peer_b).unwrap();
        // peer_c NOT subscribed

        // Registry has scores for all three
        let mut reg = TrustRegistry::new(100);
        reg.update_score(make_score(0x10, 800_000));
        reg.update_score(make_score(0x20, 200_000));
        reg.update_score(make_score(0x30, 500_000));

        let updated = reg.feed_sync_session(&session);
        // Only peer_a and peer_b should be updated (peer_c not subscribed)
        assert_eq!(updated, 2);

        // Verify trust factors were set
        let trust_a = session.peer_relay_score(peer_a).unwrap();
        let trust_b = session.peer_relay_score(peer_b).unwrap();
        assert!(trust_a > 0, "peer_a trust should be non-zero");
        assert!(trust_b > 0, "peer_b trust should be non-zero");
        assert!(
            trust_a > trust_b,
            "peer_a has higher composite → higher trust"
        );

        // peer_c not subscribed, so no relay score
        assert!(session.peer_relay_score(peer_c).is_none());
    }

    #[test]
    fn test_feed_sync_session_empty_registry() {
        use octo_sync::config::{SyncConfig, SyncRole};
        use octo_sync::session::SyncSessionManager;
        use octo_sync::test_util::MockAdapter;
        use std::sync::Arc;

        let mut mission_id = [0u8; 32];
        mission_id[0] = 0xCD;
        let config = SyncConfig::new(mission_id, SyncRole::Replicator, vec![0x03; 32]);
        let adapter: Arc<dyn octo_sync::adapter::DatabaseSyncAdapter> =
            Arc::new(MockAdapter::new(mission_id, [0x11; 32]));
        let session = SyncSessionManager::new(adapter, config, &[0x42u8; 32]).unwrap();

        let reg = TrustRegistry::new(100);
        let updated = reg.feed_sync_session(&session);
        assert_eq!(updated, 0);
    }

    // -------- C7 authoritative precedence gate (mission 0860a AC #10) --------

    #[test]
    fn admit_rejects_coalition_quarantined() {
        let reg = TrustRegistry::new(100);
        let gw = [0xAB; 32];
        let q = |g: &[u8; 32]| *g == gw; // gateway is CoalitionQuarantined
        assert!(!reg.admit_with(&gw, Some(q)));
    }

    #[test]
    fn admit_accepts_clean_gateway() {
        let reg = TrustRegistry::new(100);
        let gw = [0xCD; 32];
        let q = |_g: &[u8; 32]| false; // none quarantined
        assert!(reg.admit_with(&gw, Some(q)));
    }

    #[test]
    fn admit_with_no_consult_falls_back_to_accept() {
        // Round 2 review C7 back-compat: when `coalition_query` is `None`,
        // admit unconditionally (PoRelay-only mode, like the
        // `start_reputation_gossip` lookup-less fallback in C5).
        // Production callers MUST supply a real query.
        let reg = TrustRegistry::new(100);
        let gw = [0xEF; 32];
        assert!(reg.admit_with::<fn(&[u8; 32]) -> bool>(&gw, None));
    }

    #[test]
    fn admit_does_not_consult_underlying_scores() {
        // Authoritative precedence: even if the registry's own RelayScore
        // says "trusted", a CoalitionQuarantined gateway is refused.
        let mut reg = TrustRegistry::new(100);
        let gw = [0x55; 32];
        reg.update_score(make_score(0x55, 1_000_000)); // very high PoRelay trust
        let q = |g: &[u8; 32]| *g == gw; // but RFC-0968 says quarantined
        assert!(!reg.admit_with(&gw, Some(q)));
    }
}
