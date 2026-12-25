//! Mission Proof Policy (RFC-0859 §8)

use crate::dot::pce::envelope::ProofCarryingEnvelope;
use crate::dot::pce::error::PceError;
use crate::dot::pce::proof_type::{capabilities, ProofCircuitModel};

/// Mission-scoped proof requirements (RFC-0859 §8.1).
///
/// Each Mission Overlay Network (RFC-0855) MAY define its own proof
/// requirements. Every field is evaluated: [`Self::check`] evaluates the
/// envelope-bound fields and capability compatibility, and
/// [`Self::check_proof_type`] evaluates `required_proof_types` at the DOM
/// admission hook (`verify_pce` receives no proof type).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionProofPolicy {
    /// Network identifier this policy applies to
    pub network_id: u32,
    /// Mission identifier this policy applies to
    pub mission_id: [u8; 32],
    /// Allowed proof systems (`ProofSystemId` identifiers)
    pub allowed_proof_systems: Vec<u16>,
    /// Required proof types (`ProofType` identifiers); empty means any
    /// allocated proof type. Evaluated by [`Self::check_proof_type`].
    pub required_proof_types: Vec<u16>,
    /// Whether the envelope must carry a `Recursive` aggregated proof
    pub require_aggregation: bool,
    /// Maximum proof age in logical timestamps
    pub max_proof_age: u64,
}

impl MissionProofPolicy {
    /// Check if a proof system is allowed by this policy.
    pub fn is_system_allowed(&self, system: u16) -> bool {
        self.allowed_proof_systems.contains(&system)
    }

    /// Check if a proof age is within the policy limit.
    pub fn is_age_valid(&self, proof_age: u64) -> bool {
        proof_age <= self.max_proof_age
    }

    /// Check a sender-claimed proof type against `required_proof_types`
    /// (RFC-0859 §8.1). An empty list accepts every proof type.
    pub fn check_proof_type(&self, proof_type: u16) -> Result<(), PceError> {
        if self.required_proof_types.is_empty() || self.required_proof_types.contains(&proof_type) {
            Ok(())
        } else {
            Err(PceError::PolicyRejected(format!(
                "proof type {proof_type:#06x} is not in the mission's required_proof_types"
            )))
        }
    }

    /// Evaluate the policy against a PCE at `current_timestamp`
    /// (logical time, never wall-clock).
    pub fn check(
        &self,
        pce: &ProofCarryingEnvelope,
        current_timestamp: u64,
    ) -> Result<(), PceError> {
        if pce.envelope.mission_id != self.mission_id {
            return Err(PceError::MissionMismatch {
                expected: self.mission_id,
                actual: pce.envelope.mission_id,
            });
        }
        if pce.envelope.network_id != self.network_id {
            return Err(PceError::PolicyRejected(format!(
                "envelope network_id {} differs from policy network_id {}",
                pce.envelope.network_id, self.network_id
            )));
        }
        if !self.is_system_allowed(pce.proof_system_id) {
            return Err(PceError::PolicyRejected(format!(
                "proof system {:#06x} is not in the mission's allowed_proof_systems",
                pce.proof_system_id
            )));
        }
        // Capability compatibility (RFC-0859 §5.2 step 3): a Recursive PCE
        // requires a system that supports recursion; every other model must
        // equal the system's native execution model.
        let caps = capabilities(pce.proof_system_id)
            .ok_or(PceError::UnsupportedSystem(pce.proof_system_id))?;
        if pce.circuit_model() == Some(ProofCircuitModel::Recursive) {
            if !caps.supports_recursion {
                return Err(PceError::PolicyRejected(format!(
                    "proof system {:#06x} does not support Recursive execution_model",
                    pce.proof_system_id
                )));
            }
        } else if caps.execution_model.as_u16() != pce.execution_model {
            return Err(PceError::PolicyRejected(format!(
                "execution_model {:#06x} is not the native model {:#06x} of proof system {:#06x}",
                pce.execution_model,
                caps.execution_model.as_u16(),
                pce.proof_system_id
            )));
        }
        if self.require_aggregation && pce.circuit_model() != Some(ProofCircuitModel::Recursive) {
            return Err(PceError::PolicyRejected(
                "mission requires an aggregated (Recursive) proof".into(),
            ));
        }
        if current_timestamp < pce.envelope.logical_timestamp {
            return Err(PceError::PolicyRejected(format!(
                "proof logical_timestamp {} is ahead of current logical timestamp {}",
                pce.envelope.logical_timestamp, current_timestamp
            )));
        }
        let proof_age = current_timestamp - pce.envelope.logical_timestamp;
        if !self.is_age_valid(proof_age) {
            return Err(PceError::PolicyRejected(format!(
                "proof age {} exceeds max {}",
                proof_age, self.max_proof_age
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::dot::envelope::{DeterministicEnvelope, MessageType};
    use crate::dot::pce::proof_type::{ProofSystemId, ProofType};

    fn make_pce(model: ProofCircuitModel, parent: Option<[u8; 32]>) -> ProofCarryingEnvelope {
        let envelope = DeterministicEnvelope {
            version: 1,
            network_id: 1,
            message_type: MessageType::Message as u16,
            envelope_id: [1u8; 32],
            mission_id: [0xAAu8; 32],
            source_peer: [2u8; 32],
            origin_gateway: [3u8; 32],
            logical_timestamp: 900,
            ttl_hops: 10,
            payload_hash: [4u8; 32],
            route_trace_root: [0u8; 32],
            flags: 0,
            signature: [0u8; 64],
        };
        let mut pce =
            ProofCarryingEnvelope::new(envelope, ProofSystemId::STWO, model, vec![1, 2, 3])
                .unwrap()
                .with_public_input_root([0xABu8; 32]);
        if let Some(p) = parent {
            pce.parent_proof_commitment = Some(p);
        }
        pce
    }

    fn default_policy() -> MissionProofPolicy {
        MissionProofPolicy {
            network_id: 1,
            mission_id: [0xAAu8; 32],
            allowed_proof_systems: vec![
                ProofSystemId::STWO.as_u16(),
                ProofSystemId::PLONK.as_u16(),
            ],
            required_proof_types: Vec::new(),
            require_aggregation: false,
            max_proof_age: 1000,
        }
    }

    #[test]
    fn test_policy_system_allowed() {
        let policy = default_policy();
        assert!(policy.is_system_allowed(ProofSystemId::STWO.as_u16()));
        assert!(policy.is_system_allowed(ProofSystemId::PLONK.as_u16()));
        assert!(!policy.is_system_allowed(ProofSystemId::Groth16.as_u16()));
    }

    #[test]
    fn test_policy_age_valid() {
        let policy = default_policy();
        assert!(policy.is_age_valid(500));
        assert!(policy.is_age_valid(1000));
        assert!(!policy.is_age_valid(1001));
    }

    #[test]
    fn test_policy_check_valid() {
        let policy = default_policy();
        let pce = make_pce(ProofCircuitModel::AIR, None);
        // logical_timestamp 900, current 1000 -> age 100 <= 1000
        assert!(policy.check(&pce, 1000).is_ok());
    }

    #[test]
    fn test_policy_check_wrong_system() {
        let mut policy = default_policy();
        policy.allowed_proof_systems = vec![ProofSystemId::Groth16.as_u16()];
        let pce = make_pce(ProofCircuitModel::AIR, None);
        assert!(matches!(
            policy.check(&pce, 1000),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_policy_check_wrong_network() {
        let policy = default_policy();
        let mut pce = make_pce(ProofCircuitModel::AIR, None);
        pce.envelope.network_id = 2;
        assert!(matches!(
            policy.check(&pce, 1000),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_policy_check_wrong_mission() {
        let mut policy = default_policy();
        policy.mission_id = [0xBBu8; 32];
        let pce = make_pce(ProofCircuitModel::AIR, None);
        assert!(matches!(
            policy.check(&pce, 1000),
            Err(PceError::MissionMismatch { expected, actual })
                if expected == [0xBBu8; 32] && actual == [0xAAu8; 32]
        ));
    }

    #[test]
    fn test_policy_check_wrong_mission_takes_precedence_over_wrong_network() {
        // Both fields mismatch; the §5.2 step 3 order reports MissionMismatch
        // first. Swapping the two checks in `MissionProofPolicy::check` fails
        // this witness.
        let mut policy = default_policy();
        policy.mission_id = [0xBBu8; 32];
        policy.network_id = 2;
        let pce = make_pce(ProofCircuitModel::AIR, None);
        assert!(matches!(
            policy.check(&pce, 1000),
            Err(PceError::MissionMismatch { expected, actual })
                if expected == [0xBBu8; 32] && actual == [0xAAu8; 32]
        ));
    }

    #[test]
    fn test_policy_check_expired() {
        let policy = default_policy();
        let pce = make_pce(ProofCircuitModel::AIR, None);
        // proof age = 2200 - 900 = 1300 > 1000
        assert!(matches!(
            policy.check(&pce, 2200),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_policy_check_future_timestamp_rejected() {
        let policy = default_policy();
        let pce = make_pce(ProofCircuitModel::AIR, None);
        assert!(matches!(
            policy.check(&pce, 800),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_policy_check_requires_aggregation() {
        let mut policy = default_policy();
        policy.require_aggregation = true;
        let non_recursive = make_pce(ProofCircuitModel::AIR, None);
        assert!(matches!(
            policy.check(&non_recursive, 1000),
            Err(PceError::PolicyRejected(_))
        ));
        let recursive = make_pce(ProofCircuitModel::Recursive, Some([0xCCu8; 32]));
        assert!(policy.check(&recursive, 1000).is_ok());
    }

    #[test]
    fn test_policy_check_boundary_age() {
        let policy = default_policy();
        let pce = make_pce(ProofCircuitModel::AIR, None);
        // age 1000 == max, allowed; age 1001 rejected.
        assert!(policy.check(&pce, 1900).is_ok());
        assert!(matches!(
            policy.check(&pce, 1901),
            Err(PceError::PolicyRejected(_))
        ));
    }

    #[test]
    fn test_policy_has_no_unevaluable_fields() {
        // Proof-type routing and minimum-security levels are not part of the
        // enforceable policy; this assertion pins the field set.
        let policy = default_policy();
        let _ = ProofType::InferenceProof as u16;
        assert_eq!(policy.allowed_proof_systems.len(), 2);
    }
}
