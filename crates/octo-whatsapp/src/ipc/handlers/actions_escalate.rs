//! `actions.escalate` RPC handler.
//!
//! No escalation transport is wired, so the handler refuses with
//! `Unimplemented`. It used to mint a synthetic `escalation_token` UUID for an
//! escalation it never dispatched — an identifier an operator would quote,
//! correlate and follow up on, pointing at nothing.

use serde_json::Value;

use super::super::protocol::RpcError;
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

#[derive(Debug)]
pub struct ActionsEscalate;

#[async_trait::async_trait]
impl RpcHandler for ActionsEscalate {
    fn name(&self) -> &'static str {
        "actions.escalate"
    }
    async fn call(&self, _h: DaemonHandle, p: Value) -> Result<Value, RpcError> {
        let _target = p
            .get("target")
            .and_then(|v| v.as_str())
            .ok_or_else(|| RpcError::invalid_params("missing target".to_string()))?;
        let _reason = p
            .get("reason")
            .and_then(|v| v.as_str())
            .ok_or_else(|| RpcError::invalid_params("missing reason".to_string()))?;
        // No escalation transport exists. Minting a fresh UUID and returning it
        // as `escalation_token` handed the caller a handle to nothing — an
        // identifier an operator quotes, correlates and follows up on. Refuse.
        Err(RpcError::not_supported(
            "actions.escalate has no transport: no escalation target is wired",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;

    fn handle() -> DaemonHandle {
        let tmp = tempfile::tempdir().expect("tempdir");
        Daemon::new_for_tests(tmp.path()).1
    }

    #[tokio::test]
    async fn refuses_rather_than_minting_a_token() {
        // The handler used to mint a fresh UUID and hand it back as
        // `escalation_token` — a handle to an escalation that never happened.
        let h = handle();
        let err = ActionsEscalate
            .call(
                h,
                serde_json::json!({"target": "oncall", "reason": "alert"}),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, -32060);
        assert!(err.message.contains("no transport"));
    }

    #[tokio::test]
    async fn rejects_missing_target() {
        let h = handle();
        let err = ActionsEscalate
            .call(h, serde_json::json!({"reason": "x"}))
            .await
            .unwrap_err();
        assert_eq!(err.code, -32602);
    }

    #[tokio::test]
    async fn rejects_missing_reason() {
        let h = handle();
        let err = ActionsEscalate
            .call(h, serde_json::json!({"target": "x"}))
            .await
            .unwrap_err();
        assert_eq!(err.code, -32602);
    }
}
