//! `media.info` — look up metadata for a stored media artifact by its
//! opaque `media_ref_token`.
//!
//! No media metadata cache is wired, so the handler refuses with
//! `Unimplemented` rather than resolving every token to `null`.

use serde::Deserialize;
use serde_json::Value;

use super::super::protocol::{RpcError, RpcErrorCode};
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

#[derive(Deserialize)]
#[allow(dead_code)] // `media_ref_token` reserved for Phase 3 metadata lookup.
struct Params {
    media_ref_token: String,
}

#[derive(Debug)]
pub struct MediaInfo;

#[async_trait::async_trait]
impl RpcHandler for MediaInfo {
    fn name(&self) -> &'static str {
        "media.info"
    }

    async fn call(&self, _h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let _p: Params = serde_json::from_value(params).map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("invalid params: {e}"),
            data: None,
        })?;
        // No media metadata cache exists. Resolving every token to `null` was
        // indistinguishable from "this token has no metadata".
        Err(RpcError::not_supported(
            "media.info has no backing cache: media metadata persistence is not wired",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::Daemon;

    #[tokio::test]
    async fn media_info_refuses_rather_than_resolving_to_null() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let h = Daemon::new_for_tests(tmp.path()).1;
        let err = MediaInfo
            .call(h, serde_json::json!({"media_ref_token": "abc"}))
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::Unimplemented.as_i32());
        assert!(err.message.contains("not wired"));
    }
}
