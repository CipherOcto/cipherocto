//! `chats.list` — list chats, optionally filtered by kind.
//!
//! No chat index is wired, so the handler refuses with `Unimplemented` rather
//! than returning an empty array that a caller cannot tell from an account
//! with no chats.

use serde::Deserialize;
use serde_json::Value;

use super::super::protocol::{RpcError, RpcErrorCode};
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

#[derive(Deserialize, Default)]
#[allow(dead_code)] // `kind` / `limit` reserved for Phase 3 event-router filtering.
struct Params {
    #[serde(default)]
    kind: Option<String>, // "dm" | "group"
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug)]
pub struct ChatsList;

#[async_trait::async_trait]
impl RpcHandler for ChatsList {
    fn name(&self) -> &'static str {
        "chats.list"
    }

    async fn call(&self, _h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let _p: Params = serde_json::from_value(params).map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("invalid params: {e}"),
            data: None,
        })?;
        // No chat index exists. Returning `{"chats": [], "count": 0}` was
        // byte-identical to the answer for an account that genuinely has no
        // chats, so a caller could not tell "no chats" from "never queried".
        Err(RpcError::not_supported(
            "chats.list has no backing index: the persisted chat store is not wired",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;

    #[tokio::test]
    async fn chats_list_refuses_rather_than_reporting_no_chats() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let err = ChatsList
            .call(h, serde_json::json!({"kind": "dm"}))
            .await
            .unwrap_err();
        // An empty array was indistinguishable from an account with no chats.
        assert_eq!(err.code, RpcErrorCode::Unimplemented.as_i32());
        assert!(err.message.contains("not wired"));
    }
}
