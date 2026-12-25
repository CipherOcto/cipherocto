//! PCE Error Types (RFC-0859 Error Handling)

use thiserror::Error;

/// PCE refusal and failure variants.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum PceError {
    #[error("Proof signature verification failed: {0}")]
    InvalidSignature(String),

    #[error("proof_commitment does not match proof_blob")]
    CommitmentMismatch,

    #[error("attachment intent mismatch: expected {expected:?}, got {actual:?}")]
    IntentMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("Unsupported proof_system_id: {0:#06x}")]
    UnsupportedSystem(u16),

    #[error("Unsupported proof_type: {0:#06x}")]
    UnsupportedProofType(u16),

    #[error("Proof blob failed parsing or structure validation: {0}")]
    MalformedProof(String),

    #[error("public_inputs do not match commitment")]
    InputMismatch,

    #[error("mission mismatch: expected {expected:?}, got {actual:?}")]
    MissionMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("Mission policy rejected the proof: {0}")]
    PolicyRejected(String),

    #[error("Aggregation failure: {reason}")]
    AggregationError { reason: String },

    #[error("Proof statement mismatch: {0}")]
    StatementMismatch(String),

    #[error("Proof blob exceeds maximum size: {actual} bytes (limit: {limit})")]
    ProofBlobTooLarge { actual: usize, limit: usize },

    /// The proof system is known but no verifier is wired for it
    ///
    /// Distinct from [`PceError::InvalidSignature`] and from `Ok(false)`: both
    /// of those are verdicts about a proof, this is a statement about the
    /// verifier. A caller that cannot tell them apart will read an unverifiable
    /// proof as a valid one.
    #[error("No verifier wired for proof system {0:#06x}: this proof cannot be checked")]
    NoVerifierWired(u16),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pce_error_display() {
        let err = PceError::InvalidSignature("bad sig".into());
        assert!(err.to_string().contains("bad sig"));

        let err = PceError::CommitmentMismatch;
        assert!(err.to_string().contains("commitment"));

        let err = PceError::IntentMismatch {
            expected: [0xAA; 32],
            actual: [0xBB; 32],
        };
        assert!(err.to_string().contains("intent mismatch"));

        let err = PceError::UnsupportedSystem(0x0099);
        assert!(err.to_string().contains("0x0099"));

        let err = PceError::MalformedProof("too short".into());
        assert!(err.to_string().contains("too short"));

        let err = PceError::InputMismatch;
        assert!(err.to_string().contains("public_inputs"));

        let err = PceError::AggregationError {
            reason: "count mismatch".into(),
        };
        assert!(err.to_string().contains("count mismatch"));
    }

    #[test]
    fn test_pce_error_new_variants() {
        assert!(PceError::UnsupportedProofType(0x0099)
            .to_string()
            .contains("0x0099"));
        assert!(PceError::MissionMismatch {
            expected: [1u8; 32],
            actual: [2u8; 32]
        }
        .to_string()
        .contains("mission mismatch"));
        assert_eq!(
            PceError::PolicyRejected("system not allowed".into()).to_string(),
            "Mission policy rejected the proof: system not allowed"
        );
    }

    #[test]
    fn test_pce_error_debug() {
        let err = PceError::CommitmentMismatch;
        let debug = format!("{:?}", err);
        assert_eq!(debug, "CommitmentMismatch");
    }
}
