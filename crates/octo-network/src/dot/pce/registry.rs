//! Verifier Registry — deterministic verification-key lookup for PCE verification
//! (RFC-0859 §5.2 step 5).
//!
//! Keyed by `proof_system_id`, because the PCE wire record carries a
//! `proof_system_id` and no proof commitment selected the verifier.

use crate::dot::pce::proof_type::ProofSystemId;
use std::collections::BTreeMap;

/// Entry in the verifier registry.
#[derive(Debug, Clone)]
pub struct VerifierEntry {
    /// The proof system this verifier supports
    pub proof_system: ProofSystemId,
    /// The verification key bytes (source of the `verification_key` input to
    /// the verifier backend)
    pub verification_key: Vec<u8>,
    /// Epoch when the verifier was registered
    pub registered_at: u64,
    /// Optional expiration epoch (None = never expires)
    pub expires_at: Option<u64>,
}

/// Deterministic verifier registry using BTreeMap for canonical ordering.
///
/// Maps `proof_system_id` → `VerifierEntry`. Uses BTreeMap (not HashMap)
/// for deterministic iteration order.
#[derive(Debug, Clone)]
pub struct VerifierRegistry {
    /// proof_system_id → VerifierEntry
    entries: BTreeMap<u16, VerifierEntry>,
}

impl VerifierRegistry {
    /// Create a new empty registry.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Register a verifier for a proof system id. Returns true if this is a
    /// new entry.
    pub fn register(&mut self, proof_system_id: u16, entry: VerifierEntry) -> bool {
        let is_new = !self.entries.contains_key(&proof_system_id);
        self.entries.insert(proof_system_id, entry);
        is_new
    }

    /// Look up a verifier by proof system id.
    pub fn lookup(&self, proof_system_id: u16) -> Option<&VerifierEntry> {
        self.entries.get(&proof_system_id)
    }

    /// Remove a verifier for a proof system id. Returns true if it existed.
    pub fn remove(&mut self, proof_system_id: u16) -> bool {
        self.entries.remove(&proof_system_id).is_some()
    }

    /// Evict expired entries. Returns the number removed.
    pub fn evict_expired(&mut self, current_epoch: u64) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, entry| match entry.expires_at {
            Some(expiry) => current_epoch < expiry,
            None => true, // never expires
        });
        before - self.entries.len()
    }

    /// Number of registered verifiers.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for VerifierRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(system: ProofSystemId, epoch: u64) -> VerifierEntry {
        VerifierEntry {
            proof_system: system,
            verification_key: vec![0xAA; 32],
            registered_at: epoch,
            expires_at: None,
        }
    }

    fn make_expiring_entry(system: ProofSystemId, epoch: u64, expires: u64) -> VerifierEntry {
        VerifierEntry {
            proof_system: system,
            verification_key: vec![0xBB; 32],
            registered_at: epoch,
            expires_at: Some(expires),
        }
    }

    #[test]
    fn test_registry_register_and_lookup() {
        let mut reg = VerifierRegistry::new();
        let id = ProofSystemId::STWO.as_u16();
        assert!(reg.register(id, make_entry(ProofSystemId::STWO, 100)));
        assert!(!reg.register(id, make_entry(ProofSystemId::STWO, 200))); // update
        assert_eq!(reg.len(), 1);

        let entry = reg.lookup(id).unwrap();
        assert_eq!(entry.proof_system, ProofSystemId::STWO);
        assert_eq!(entry.registered_at, 200); // updated
    }

    #[test]
    fn test_registry_remove() {
        let mut reg = VerifierRegistry::new();
        let id = ProofSystemId::PLONK.as_u16();
        reg.register(id, make_entry(ProofSystemId::PLONK, 100));
        assert!(reg.remove(id));
        assert!(!reg.remove(id)); // already gone
        assert!(reg.is_empty());
    }

    #[test]
    fn test_registry_evict_expired() {
        let mut reg = VerifierRegistry::new();
        reg.register(
            ProofSystemId::STWO.as_u16(),
            make_expiring_entry(ProofSystemId::STWO, 100, 200),
        );
        reg.register(
            ProofSystemId::PLONK.as_u16(),
            make_expiring_entry(ProofSystemId::PLONK, 100, 500),
        );
        reg.register(
            ProofSystemId::Groth16.as_u16(),
            make_entry(ProofSystemId::Groth16, 100), // never expires
        );

        assert_eq!(reg.len(), 3);
        let evicted = reg.evict_expired(300);
        assert_eq!(evicted, 1); // only STWO expired
        assert_eq!(reg.len(), 2);
        assert!(reg.lookup(ProofSystemId::STWO.as_u16()).is_none());
        assert!(reg.lookup(ProofSystemId::PLONK.as_u16()).is_some());
        assert!(reg.lookup(ProofSystemId::Groth16.as_u16()).is_some());
    }

    #[test]
    fn test_registry_deterministic_ordering() {
        let mut reg = VerifierRegistry::new();
        reg.register(
            ProofSystemId::Cairo.as_u16(),
            make_entry(ProofSystemId::Cairo, 100),
        );
        reg.register(
            ProofSystemId::STWO.as_u16(),
            make_entry(ProofSystemId::STWO, 100),
        );
        reg.register(
            ProofSystemId::PLONK.as_u16(),
            make_entry(ProofSystemId::PLONK, 100),
        );

        // BTreeMap iterates in sorted key order
        let keys: Vec<u16> = reg.entries.keys().copied().collect();
        assert_eq!(
            keys,
            vec![
                ProofSystemId::STWO.as_u16(),
                ProofSystemId::PLONK.as_u16(),
                ProofSystemId::Cairo.as_u16()
            ]
        );
    }

    #[test]
    fn test_registry_lookup_nonexistent() {
        let reg = VerifierRegistry::new();
        assert!(reg.lookup(0x0099).is_none());
    }
}
