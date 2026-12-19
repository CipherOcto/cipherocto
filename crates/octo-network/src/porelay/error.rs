//! PoRelay Error Types (RFC-0860 §9)

use thiserror::Error;

/// PoRelay Error Enum — 8 variants with normative wire discriminants
#[derive(Error, Debug, Clone, PartialEq, Eq)]
#[repr(u16)]
pub enum PoRelayError {
    /// Proof signature verification failed
    #[error("Invalid signature on proof")]
    InvalidSignature = 0x0001,

    /// Proof epoch is stale or future
    #[error("Invalid epoch: {got}, expected range [{min}, {max}]")]
    InvalidEpoch { got: u64, min: u64, max: u64 } = 0x0002,

    /// Gateway not found in trust registry
    #[error("Gateway not found in trust registry: {gateway_id:?}")]
    GatewayNotFound { gateway_id: [u8; 32] } = 0x0003,

    /// Proof replay detected
    #[error("Proof replay detected for gateway {gateway_id:?}")]
    ReplayDetected { gateway_id: [u8; 32] } = 0x0004,

    /// Insufficient stake for proof generation
    #[error("Insufficient stake: have {have}, need {need}")]
    InsufficientStake { have: u64, need: u64 } = 0x0005,

    /// Diversity constraint violation
    #[error("Diversity constraint violation: {reason}")]
    DiversityViolation { reason: &'static str } = 0x0006,

    /// Slashing threshold exceeded
    #[error("Slashing triggered: {reason}")]
    SlashingTriggered { reason: String } = 0x0007,

    /// Required external anchor (destination receipt or peer attestation)
    /// absent or its signature fails verification
    #[error("Required anchor absent or invalid: {reason}")]
    InvalidAnchor { reason: &'static str } = 0x0008,
}

impl PoRelayError {
    /// Normative RFC-0860 §9 wire discriminant (`0x0001`–`0x0008`).
    pub fn code(&self) -> u16 {
        match self {
            PoRelayError::InvalidSignature => 0x0001,
            PoRelayError::InvalidEpoch { .. } => 0x0002,
            PoRelayError::GatewayNotFound { .. } => 0x0003,
            PoRelayError::ReplayDetected { .. } => 0x0004,
            PoRelayError::InsufficientStake { .. } => 0x0005,
            PoRelayError::DiversityViolation { .. } => 0x0006,
            PoRelayError::SlashingTriggered { .. } => 0x0007,
            PoRelayError::InvalidAnchor { .. } => 0x0008,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display() {
        let err = PoRelayError::InvalidSignature;
        assert!(format!("{err}").contains("Invalid signature"));

        let err = PoRelayError::InsufficientStake {
            have: 100,
            need: 500,
        };
        assert!(format!("{err}").contains("100"));
        assert!(format!("{err}").contains("500"));
    }

    #[test]
    fn test_error_discriminants() {
        assert_eq!(PoRelayError::InvalidSignature.code(), 0x0001);
        assert_eq!(
            PoRelayError::InvalidEpoch {
                got: 0,
                min: 0,
                max: 0
            }
            .code(),
            0x0002
        );
        assert_eq!(
            PoRelayError::GatewayNotFound {
                gateway_id: [0u8; 32]
            }
            .code(),
            0x0003
        );
        assert_eq!(
            PoRelayError::ReplayDetected {
                gateway_id: [0u8; 32]
            }
            .code(),
            0x0004
        );
        assert_eq!(
            PoRelayError::InsufficientStake { have: 0, need: 0 }.code(),
            0x0005
        );
        assert_eq!(
            PoRelayError::DiversityViolation { reason: "x" }.code(),
            0x0006
        );
        assert_eq!(
            PoRelayError::SlashingTriggered {
                reason: String::new()
            }
            .code(),
            0x0007
        );
        assert_eq!(PoRelayError::InvalidAnchor { reason: "x" }.code(), 0x0008);
    }
}
