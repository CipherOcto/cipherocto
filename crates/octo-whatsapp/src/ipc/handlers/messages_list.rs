//! `messages.list` — no persisted message index exists, so the handler
//! refuses with `Unimplemented` rather than returning an empty list that a
//! caller cannot tell from a peer with no messages.

use serde::Deserialize;
use serde_json::Value;

use super::super::protocol::{RpcError, RpcErrorCode};
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

#[derive(Deserialize, Default)]
#[allow(dead_code)] // `peer` / `since` / `limit` reserved for Phase 3 event-router filtering.
struct Params {
    #[serde(default)]
    peer: Option<String>,
    #[serde(default)]
    since: Option<i64>,
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Debug)]
pub struct MessagesList;

#[async_trait::async_trait]
impl RpcHandler for MessagesList {
    fn name(&self) -> &'static str {
        "messages.list"
    }

    async fn call(&self, _h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let _p: Params = serde_json::from_value(params).map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("invalid params: {e}"),
            data: None,
        })?;
        // No persisted message index exists. An empty array was
        // indistinguishable from "this peer has no messages".
        Err(RpcError::not_supported(
            "messages.list has no backing index: the persisted message store is not wired",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;

    #[tokio::test]
    async fn messages_list_refuses_rather_than_reporting_no_messages() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let err = MessagesList
            .call(h, serde_json::json!({"limit": 10}))
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::Unimplemented.as_i32());
        assert!(err.message.contains("not wired"));
    }
}
