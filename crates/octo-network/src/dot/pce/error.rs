//! PCE Error Types (RFC-0859 §10)

use thiserror::Error;

/// PCE Error Enum — eight variants
#[derive(Error, Debug)]
pub enum PceError {
    #[error("Proof signature verification failed: {0}")]
    InvalidSignature(String),

    #[error("proof_commitment does not match proof_blob")]
    CommitmentMismatch,

    #[error("Unsupported proof_system_id: {0:#06x}")]
    UnsupportedSystem(u16),

    #[error("Proof blob failed parsing or structure validation: {0}")]
    MalformedProof(String),

    #[error("public_inputs do not match commitment")]
    InputMismatch,

    #[error("Aggregation failure: {reason}")]
    AggregationError { reason: String },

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
    fn test_pce_error_debug() {
        let err = PceError::CommitmentMismatch;
        let debug = format!("{:?}", err);
        assert_eq!(debug, "CommitmentMismatch");
    }
}
