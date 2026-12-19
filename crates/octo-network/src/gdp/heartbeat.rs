//! Gateway Heartbeat (RFC-0851 §12, references RFC-0860 §3.2)
//!
//! The canonical `GatewayHeartbeat` struct is defined in RFC-0860 §3.2 and
//! implemented in `crate::porelay::heartbeat`; GDP re-exports that definition
//! and adds only the GDP expiry rule.

pub use crate::porelay::heartbeat::{GatewayHeartbeat, LoadClass, UptimeClass};

impl GatewayHeartbeat {
    /// Check if heartbeat is expired given a timeout threshold
    pub fn is_expired(&self, current_epoch: u64, timeout_epochs: u64) -> bool {
        current_epoch > self.logical_timestamp.saturating_add(timeout_epochs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> GatewayHeartbeat {
        GatewayHeartbeat {
            gateway_id: [1u8; 32],
            epoch: 1,
            sequence: 1,
            active_routes: 5,
            load_class: 100,
            uptime_class: 200,
            logical_timestamp: 1000,
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_heartbeat_signing_bytes() {
        let hb = sample();
        let b1 = hb.signing_message();
        let b2 = hb.signing_message();
        assert_eq!(b1, b2);
    }

    #[test]
    fn test_heartbeat_signing_excludes_signature() {
        let mut hb = sample();
        let b1 = hb.signing_message();
        hb.signature = [0xFFu8; 64];
        let b2 = hb.signing_message();
        assert_eq!(b1, b2);
    }

    #[test]
    fn test_heartbeat_not_expired() {
        let hb = sample();
        assert!(!hb.is_expired(1050, 100));
    }

    #[test]
    fn test_heartbeat_expired() {
        let hb = sample();
        assert!(hb.is_expired(1200, 100));
    }

    #[test]
    fn test_heartbeat_exact_boundary() {
        let hb = sample();
        // 1100 == 1000 + 100, should NOT be expired (strict >)
        assert!(!hb.is_expired(1100, 100));
    }
}
