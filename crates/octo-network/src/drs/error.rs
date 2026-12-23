//! DRS Error Types (RFC-0856 §19)

use thiserror::Error;

use crate::drs::domain::RouteDomain;

/// DRS error enum — every refusal named by RFC-0856 §19.
#[derive(Error, Debug)]
pub enum DrsError {
    #[error("Route not found: {route_id:?}")]
    RouteNotFound { route_id: [u8; 32] },

    #[error("Invalid weights — field: {field}")]
    InvalidWeights { field: String },

    #[error("Invalid weight schedule: {reason}")]
    InvalidWeightSchedule { reason: String },

    #[error("Route cache full: max {max_entries} entries")]
    CacheFull { max_entries: u32 },

    #[error("Invalid route domain: {domain:?}")]
    InvalidRouteDomain { domain: RouteDomain },

    #[error("Route domain mismatch: route {route_domain:?}, receiving {receiving_domain:?}")]
    DomainMismatch {
        route_domain: RouteDomain,
        receiving_domain: RouteDomain,
    },

    #[error("Signature verification failed")]
    SignatureVerificationFailed,

    #[error("Unsupported signature algorithm: {algorithm:?}")]
    UnsupportedAlgorithm { algorithm: [u8; 16] },

    #[error("Signature algorithm unavailable: {algorithm:?}")]
    AlgorithmUnavailable { algorithm: [u8; 16] },

    #[error("Gateway identity mismatch: expected {expected:?}, derived {derived:?}")]
    GatewayIdMismatch {
        expected: [u8; 32],
        derived: [u8; 32],
    },

    #[error("Trust root mismatch: expected {expected:?}, actual {actual:?}")]
    TrustRootMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("Trust root epoch mismatch: expected {expected}, actual {actual}")]
    TrustRootEpochMismatch { expected: u64, actual: u64 },

    #[error("Trust root entry-count mismatch: expected {expected}, actual {actual}")]
    TrustRootEntryCountMismatch { expected: u64, actual: u64 },

    #[error("Trust state at epoch {epoch} is not verified against a consensus TrustRoot")]
    TrustRootUnverified { epoch: u64 },

    #[error("Trust state epoch {trust_epoch} is stale at current epoch {current_epoch}")]
    TrustStateStale {
        trust_epoch: u64,
        current_epoch: u64,
    },

    #[error("Relay composite score {composite} exceeds maximum {max}")]
    TrustScoreOutOfRange { composite: u64, max: u64 },

    #[error("Trust score mismatch for gateway: expected {expected}, got {actual}")]
    TrustScoreMismatch { expected: u64, actual: u64 },

    #[error("Trust entry missing for gateway {gateway_id:?} at epoch {epoch}")]
    TrustEntryMissing { gateway_id: [u8; 32], epoch: u64 },

    #[error("Trust root unavailable for epoch {epoch}")]
    TrustRootUnavailable { epoch: u64 },

    #[error("Invalid route — field: {field}")]
    InvalidRoute { field: String },

    #[error("Route expired")]
    RouteExpired,

    #[error("Route not fresh: route_epoch {route_epoch}, current_epoch {current_epoch}")]
    RouteNotFresh {
        route_epoch: u64,
        current_epoch: u64,
    },

    #[error("Route replay detected: {route_id:?}")]
    ReplayDetected { route_id: [u8; 32] },

    #[error("Route revoked: {route_id:?}")]
    RouteRevoked { route_id: [u8; 32] },

    #[error("Invalid mission route policy — field: {field}")]
    InvalidMissionPolicy { field: String },

    #[error("Mission policy rejected route {route_id:?}: {reason}")]
    MissionPolicyRejected { route_id: [u8; 32], reason: String },

    #[error("Invalid revocation — reason: {reason}")]
    InvalidRevocation { reason: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drs_error_display() {
        let err = DrsError::RouteNotFound {
            route_id: [0xAA; 32],
        };
        assert!(format!("{err}").contains("Route not found"));

        let err = DrsError::InvalidWeights {
            field: "trust_weight".into(),
        };
        assert!(format!("{err}").contains("trust_weight"));

        let err = DrsError::CacheFull { max_entries: 1000 };
        assert!(format!("{err}").contains("1000"));

        let err = DrsError::SignatureVerificationFailed;
        assert!(format!("{err}").contains("Signature"));
    }

    #[test]
    fn test_drs_error_debug() {
        let err = DrsError::InvalidWeights {
            field: "trust_weight".into(),
        };
        let debug = format!("{:?}", err);
        assert!(debug.contains("InvalidWeights"));
    }

    #[test]
    fn test_invalid_route_domain_carries_domain() {
        let domain = RouteDomain::mission(7, [0xBB; 32]);
        let err = DrsError::InvalidRouteDomain { domain };
        assert!(format!("{err}").contains("network_id"));
    }
}
