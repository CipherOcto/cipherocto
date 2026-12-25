//! Proof system and circuit model enums (RFC-0859 §3.1, §3.2, §4.1)

/// Proof system identifier — 8 allocated proof systems (RFC-0859 §3.1)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ProofSystemId {
    /// StarkWare STWO — STARK prover, no trusted setup, SIMD-optimized
    STWO = 0x0001,
    /// RISC Zero — zkVM, RISC-V execution traces
    RiscZero = 0x0002,
    /// SP1 — zkVM, RISC-V, recursive proving
    SP1 = 0x0003,
    /// Winterfell — STARK prover by Meta, AIR-based
    Winterfell = 0x0004,
    /// Halo2 — SNARK, no trusted setup, IPA-based
    Halo2 = 0x0005,
    /// Groth16 — SNARK, smallest proofs, requires trusted setup
    Groth16 = 0x0006,
    /// PLONK — Universal SNARK, no per-circuit trusted setup
    PLONK = 0x0007,
    /// Cairo — StarkWare's native execution model
    Cairo = 0x0008,
}

impl ProofSystemId {
    /// Convert from u16 value to enum variant.
    pub fn from_u16(val: u16) -> Option<Self> {
        match val {
            0x0001 => Some(Self::STWO),
            0x0002 => Some(Self::RiscZero),
            0x0003 => Some(Self::SP1),
            0x0004 => Some(Self::Winterfell),
            0x0005 => Some(Self::Halo2),
            0x0006 => Some(Self::Groth16),
            0x0007 => Some(Self::PLONK),
            0x0008 => Some(Self::Cairo),
            _ => None,
        }
    }

    /// Return the `u16` wire discriminant.
    pub fn as_u16(self) -> u16 {
        self as u16
    }
}

/// Proof circuit model — circuit type classification (RFC-0859 §3.2)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ProofCircuitModel {
    /// AIR constraints (STARK-native)
    AIR = 0x0001,
    /// R1CS (rank-1 constraint system, SNARK-native)
    R1CS = 0x0002,
    /// PLONKish (customizable gate constraints)
    PLONKISH = 0x0003,
    /// zkVM (virtual machine execution trace)
    ZkVm = 0x0004,
    /// Recursive composition of inner proofs
    Recursive = 0x0005,
}

impl ProofCircuitModel {
    /// Convert a `u16` wire value into a circuit model.
    pub fn from_u16(val: u16) -> Option<Self> {
        match val {
            0x0001 => Some(Self::AIR),
            0x0002 => Some(Self::R1CS),
            0x0003 => Some(Self::PLONKISH),
            0x0004 => Some(Self::ZkVm),
            0x0005 => Some(Self::Recursive),
            _ => None,
        }
    }

    /// Return the `u16` wire discriminant.
    pub fn as_u16(self) -> u16 {
        self as u16
    }
}

/// Normative capability record for one allocated `ProofSystemId`
/// (RFC-0859 §3.3). Returned by [`capabilities`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProofSystemCapabilities {
    pub system_id: ProofSystemId,
    pub execution_model: ProofCircuitModel,
    pub requires_trusted_setup: bool,
    pub supports_recursion: bool,
    pub quantum_resistant: bool,
}

/// Return the capability row for an allocated proof system, or `None` for an
/// unallocated id (RFC-0859 §3.3).
pub fn capabilities(system_id: u16) -> Option<ProofSystemCapabilities> {
    let row = |system_id: ProofSystemId,
               execution_model: ProofCircuitModel,
               requires_trusted_setup: bool,
               supports_recursion: bool,
               quantum_resistant: bool| ProofSystemCapabilities {
        system_id,
        execution_model,
        requires_trusted_setup,
        supports_recursion,
        quantum_resistant,
    };
    Some(match ProofSystemId::from_u16(system_id)? {
        ProofSystemId::STWO => row(
            ProofSystemId::STWO,
            ProofCircuitModel::AIR,
            false,
            true,
            true,
        ),
        ProofSystemId::RiscZero => row(
            ProofSystemId::RiscZero,
            ProofCircuitModel::ZkVm,
            false,
            true,
            true,
        ),
        ProofSystemId::SP1 => row(
            ProofSystemId::SP1,
            ProofCircuitModel::ZkVm,
            false,
            true,
            true,
        ),
        ProofSystemId::Winterfell => row(
            ProofSystemId::Winterfell,
            ProofCircuitModel::AIR,
            false,
            true,
            true,
        ),
        ProofSystemId::Halo2 => row(
            ProofSystemId::Halo2,
            ProofCircuitModel::PLONKISH,
            false,
            true,
            false,
        ),
        ProofSystemId::Groth16 => row(
            ProofSystemId::Groth16,
            ProofCircuitModel::R1CS,
            true,
            false,
            false,
        ),
        ProofSystemId::PLONK => row(
            ProofSystemId::PLONK,
            ProofCircuitModel::PLONKISH,
            false,
            true,
            false,
        ),
        ProofSystemId::Cairo => row(
            ProofSystemId::Cairo,
            ProofCircuitModel::AIR,
            false,
            true,
            true,
        ),
    })
}

/// Proof type classification (RFC-0859 §4.1)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum ProofType {
    /// AI inference execution proof (RFC-0630)
    InferenceProof = 0x0001,
    /// Dataset integrity proof (RFC-0631)
    DatasetIntegrityProof = 0x0002,
    /// Mission execution correctness proof
    MissionExecutionProof = 0x0003,
    /// Relay behavior proof
    RelayProof = 0x0004,
    /// Validator attestation proof
    ValidatorAttestation = 0x0005,
    /// Aggregated recursive proof (RFC-0650)
    AggregatedProof = 0x0006,
    /// Membership proof
    MembershipProof = 0x0007,
    /// State transition proof
    StateTransitionProof = 0x0008,
    // 0x0009-0xFFFE: Reserved for future proof types
    // 0xFFFF: Custom proof type (use Custom(u16) wrapper)
}

/// Proof type with support for custom types beyond the standard range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProofTypeValue {
    /// Standard proof type from the enum
    Standard(ProofType),
    /// Custom proof type with application-defined identifier
    Custom(u16),
}

impl ProofTypeValue {
    /// Get the raw u16 value.
    pub fn as_u16(&self) -> u16 {
        match self {
            Self::Standard(pt) => *pt as u16,
            Self::Custom(val) => *val,
        }
    }

    /// Parse from u16, returning Standard for known variants, Custom for others.
    pub fn from_u16(val: u16) -> Self {
        match val {
            0x0001 => Self::Standard(ProofType::InferenceProof),
            0x0002 => Self::Standard(ProofType::DatasetIntegrityProof),
            0x0003 => Self::Standard(ProofType::MissionExecutionProof),
            0x0004 => Self::Standard(ProofType::RelayProof),
            0x0005 => Self::Standard(ProofType::ValidatorAttestation),
            0x0006 => Self::Standard(ProofType::AggregatedProof),
            0x0007 => Self::Standard(ProofType::MembershipProof),
            0x0008 => Self::Standard(ProofType::StateTransitionProof),
            _ => Self::Custom(val),
        }
    }
}

/// Verdict returned by a wired proof verifier (RFC-0859 §5.1).
///
/// Structural refusals are carried by `PceError`; this enum carries only the
/// cryptographic verdict once a verifier backend exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VerificationResult {
    /// Proof is valid — computation was performed correctly
    Valid = 0x00,
    /// Proof is invalid — verification failed
    Invalid = 0x01,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_proof_system_id_repr() {
        assert_eq!(ProofSystemId::STWO as u16, 0x0001);
        assert_eq!(ProofSystemId::Cairo as u16, 0x0008);
    }

    #[test]
    fn test_proof_system_id_from_u16() {
        assert_eq!(ProofSystemId::from_u16(0x0001), Some(ProofSystemId::STWO));
        assert_eq!(ProofSystemId::from_u16(0x0008), Some(ProofSystemId::Cairo));
        assert_eq!(ProofSystemId::from_u16(0x0099), None);
    }

    #[test]
    fn test_proof_circuit_model_repr() {
        assert_eq!(ProofCircuitModel::AIR as u16, 0x0001);
        assert_eq!(ProofCircuitModel::Recursive as u16, 0x0005);
    }

    #[test]
    fn test_proof_type_repr() {
        assert_eq!(ProofType::InferenceProof as u16, 0x0001);
        assert_eq!(ProofType::StateTransitionProof as u16, 0x0008);
    }

    #[test]
    fn test_verification_result_repr() {
        assert_eq!(VerificationResult::Valid as u8, 0x00);
        assert_eq!(VerificationResult::Invalid as u8, 0x01);
    }

    #[test]
    fn test_proof_circuit_model_from_u16() {
        assert_eq!(
            ProofCircuitModel::from_u16(0x0001),
            Some(ProofCircuitModel::AIR)
        );
        assert_eq!(
            ProofCircuitModel::from_u16(0x0005),
            Some(ProofCircuitModel::Recursive)
        );
        assert_eq!(ProofCircuitModel::from_u16(0x0000), None);
        assert_eq!(ProofCircuitModel::from_u16(0x0099), None);
    }

    #[test]
    fn test_verification_result_equality() {
        assert_eq!(VerificationResult::Valid, VerificationResult::Valid);
        assert_ne!(VerificationResult::Valid, VerificationResult::Invalid);
    }

    #[test]
    fn capability_table_matches_the_eight_rows() {
        let rows = [
            (
                ProofSystemId::STWO,
                ProofCircuitModel::AIR,
                false,
                true,
                true,
            ),
            (
                ProofSystemId::RiscZero,
                ProofCircuitModel::ZkVm,
                false,
                true,
                true,
            ),
            (
                ProofSystemId::SP1,
                ProofCircuitModel::ZkVm,
                false,
                true,
                true,
            ),
            (
                ProofSystemId::Winterfell,
                ProofCircuitModel::AIR,
                false,
                true,
                true,
            ),
            (
                ProofSystemId::Halo2,
                ProofCircuitModel::PLONKISH,
                false,
                true,
                false,
            ),
            (
                ProofSystemId::Groth16,
                ProofCircuitModel::R1CS,
                true,
                false,
                false,
            ),
            (
                ProofSystemId::PLONK,
                ProofCircuitModel::PLONKISH,
                false,
                true,
                false,
            ),
            (
                ProofSystemId::Cairo,
                ProofCircuitModel::AIR,
                false,
                true,
                true,
            ),
        ];
        for (system, model, trusted, recursion, quantum) in rows {
            let caps = capabilities(system.as_u16()).expect("allocated id");
            assert_eq!(caps.system_id, system);
            assert_eq!(caps.execution_model, model);
            assert_eq!(caps.requires_trusted_setup, trusted);
            assert_eq!(caps.supports_recursion, recursion);
            assert_eq!(caps.quantum_resistant, quantum);
        }
        // Unallocated ids return None.
        assert!(capabilities(0x0000).is_none());
        assert!(capabilities(0x0009).is_none());
        assert!(capabilities(0xFFFF).is_none());
    }
}
