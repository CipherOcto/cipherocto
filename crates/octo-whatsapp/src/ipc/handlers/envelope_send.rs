//! `envelope.send` — send a DOT envelope to a peer, with
//! deterministic Text vs Native mode selection per RFC-0850 §8.6.
//!
//! **No transport is wired.** The handler validates its input, encodes the
//! file, selects the mode, and then **refuses** with `Unimplemented`. It used
//! to answer `{"status": "queued_for_phase2"}`, which told a caller the
//! envelope was accepted and pending when nothing was queued and no later
//! event would deliver it.
//!
//! Mode selection (RFC-0850 §8.6) still runs and is reported in the refusal's
//! `data`:
//!   - Encoded `DOT/1/{base64}` length <= `max_text_bytes` (65536):
//!     `"text"` — single inline message.
//!   - Encoded length > `max_text_bytes`:
//!     `"native"` — `upload_media` + DOT/2 reference.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{json, Value};

use super::super::protocol::{RpcError, RpcErrorCode};
use super::super::server::RpcHandler;
use crate::daemon::DaemonHandle;

/// Maximum inline-text payload size per RFC-0850 §8.6.
/// Mirrors `send_text::MAX_TEXT_BYTES` — kept in sync by hand (the
/// RPC handlers compile against `octo-adapter-whatsapp` constants
/// indirectly through this single source).
pub const MAX_TEXT_BYTES: usize = 65_536;

#[derive(Deserialize)]
struct Params {
    /// E.164 phone number or `<digits>@s.whatsapp.net` / `@lid` /
    /// `<digits>@g.us` peer.
    peer: String,
    /// Path to a file of wire bytes (NOT a DOT/1/-encoded string —
    /// use `envelope.send-native` if the input is already encoded).
    file: PathBuf,
}

#[derive(Debug)]
pub struct EnvelopeSend;

#[async_trait::async_trait]
impl RpcHandler for EnvelopeSend {
    fn name(&self) -> &'static str {
        "envelope.send"
    }

    async fn call(&self, _h: DaemonHandle, params: Value) -> Result<Value, RpcError> {
        let p: Params = serde_json::from_value(params).map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("invalid params: {e}"),
            data: None,
        })?;

        // Validate the peer shape up front. Phase 2 doesn't actually
        // send, but a malformed peer should fail before we read the
        // file off disk.
        let _jid = crate::jids::peer_to_jid(&p.peer).map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("invalid peer: {e}"),
            data: Some(json!({
                "expected_format": "E.164 or <digits>@s.whatsapp.net or <digits>@lid or <digits>@g.us",
            })),
        })?;

        let wire = tokio::fs::read(&p.file).await.map_err(|e| RpcError {
            code: RpcErrorCode::InvalidParams.as_i32(),
            message: format!("cannot read {:?}: {e}", p.file),
            data: None,
        })?;

        let encoded = octo_adapter_whatsapp::WhatsAppWebAdapter::encode_envelope(&wire);
        let encoded_len = encoded.len();
        let mode = if encoded_len <= MAX_TEXT_BYTES {
            "text"
        } else {
            "native"
        };

        // The transport is NOT wired. Reporting `"status": "queued_for_phase2"`
        // told the caller the envelope was accepted and pending delivery when
        // nothing was read into a queue, nothing was scheduled, and no later
        // event will ever deliver it. Refuse instead: `Unimplemented` is the
        // code the tree already uses for a path that does not exist.
        //
        // The pre-flight validation above and the mode selection stay: they are
        // real checks, and the mode is reported in `data` so a caller can see
        // which path the payload would have taken once the transport lands.
        Err(RpcError {
            code: RpcErrorCode::Unimplemented.as_i32(),
            message: "envelope.send has no transport: the adapter send path is not wired"
                .to_string(),
            data: Some(json!({
                "peer": p.peer,
                "encoded_len": encoded_len,
                "wire_bytes": wire.len(),
                "mode": mode,
            })),
        })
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

    #[test]
    fn name_is_envelope_send() {
        assert_eq!(EnvelopeSend.name(), "envelope.send");
    }

    #[test]
    fn max_text_bytes_matches_send_text_ceiling() {
        // Two handlers enforce the same RFC-0850 §8.6 ceiling. Drift
        // here is a wire-format bug; assert equality at compile-time
        // so the test runner flags divergence.
        assert_eq!(MAX_TEXT_BYTES, super::super::send_text::MAX_TEXT_BYTES);
    }

    #[tokio::test]
    async fn invalid_params_returns_minus_32602() {
        // Missing `file` field — Params deserialization fails.
        let err = EnvelopeSend
            .call(handle(), serde_json::json!({"peer": "+15551234567"}))
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::InvalidParams.as_i32());
    }

    #[tokio::test]
    async fn invalid_peer_returns_minus_32602_with_data() {
        // Valid params shape but malformed peer (too few digits).
        let err = EnvelopeSend
            .call(
                handle(),
                serde_json::json!({
                    "peer": "123",  // under 7-digit minimum
                    "file": "/tmp/whatever.bin",
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::InvalidParams.as_i32());
        // data hints at the expected peer format.
        assert!(err.data.is_some());
        assert_eq!(
            err.data.unwrap()["expected_format"],
            "E.164 or <digits>@s.whatsapp.net or <digits>@lid or <digits>@g.us"
        );
    }

    #[tokio::test]
    async fn text_mode_path_refuses_and_reports_the_mode() {
        // Small file → encoded_len <= MAX_TEXT_BYTES → mode = "text".
        // The handler refuses: the transport is not wired. What it must NOT do
        // is report a queued status for an envelope that was never queued.
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("wire.bin");
        let wire = vec![0xAA; 32]; // tiny payload
        std::fs::write(&f, &wire).unwrap();
        let err = EnvelopeSend
            .call(
                handle(),
                serde_json::json!({
                    "peer": "+15551234567",
                    "file": f,
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::Unimplemented.as_i32());
        let data = err.data.expect("refusal carries the computed facts");
        assert_eq!(data["peer"], "+15551234567");
        assert_eq!(data["mode"], "text");
        assert_eq!(data["wire_bytes"], wire.len());
        // encoded_len > 0 because the DOT/1/ prefix adds bytes.
        assert!(data["encoded_len"].as_u64().unwrap() > 0);
    }

    #[tokio::test]
    async fn native_mode_path_refuses_and_reports_the_mode() {
        // File larger than MAX_TEXT_BYTES once base64-encoded → mode = "native".
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("wire.bin");
        // Use raw bytes that base64-encode to > 65_536 chars.
        let wire = vec![0xBB; 50_000];
        std::fs::write(&f, &wire).unwrap();
        let err = EnvelopeSend
            .call(
                handle(),
                serde_json::json!({
                    "peer": "1234567890@s.whatsapp.net",
                    "file": f,
                }),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, RpcErrorCode::Unimplemented.as_i32());
        let data = err.data.expect("refusal carries the computed facts");
        assert_eq!(data["mode"], "native");
        assert_eq!(data["wire_bytes"], wire.len());
    }
}
