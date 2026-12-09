//! Bluesky (AT Protocol) adapter for DOT (RFC-0850 S8.1, PlatformType::Bluesky)
//!
//! Bridges DOT envelopes to Bluesky via the AT Protocol (XRPC API).
//! Uses app password authentication (OAuth2-like flow with session JWT).

// Clippy `[disallowed-methods]` allowlist: this is a messaging-platform
// adapter (NOT an LLM model provider). The cipherocto capability
// token boundary lives at `quota-router-core/src/egress/`; this
// adapter talks to the AT Protocol XRPC API using platform-issued
// credentials.
#![allow(clippy::disallowed_methods)]

//! ## Configuration
//!
//! ```json
//! {
//!   "handle": "alice.bsky.social",
//!   "app_password": "xxxx-xxxx-xxxx-xxxx",
//!   "pds_url": "https://bsky.social"
//! }
//! ```

use async_trait::async_trait;
use base64::Engine;
use parking_lot::Mutex;
use std::sync::Arc;

use octo_network::dot::adapters::{
    CapabilityReport, DeliveryReceipt, MediaCapabilities, PlatformAdapter, RawPlatformMessage,
};
use octo_network::dot::domain::{BroadcastDomainId, PlatformType};
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;
use octo_network::dot::fragment_frame::{self, FrameReassemblyStore};
use octo_time::wall::WallClock;

// ── Configuration ──────────────────────────────────────────────────

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct BlueskyConfig {
    /// Bluesky handle (e.g., "alice.bsky.social")
    pub handle: String,
    /// App password (NOT account password)
    pub app_password: String,
    /// PDS URL (optional, default: https://bsky.social)
    #[serde(default = "default_pds_url")]
    pub pds_url: String,
}

fn default_pds_url() -> String {
    "https://bsky.social".to_string()
}

impl std::fmt::Debug for BlueskyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlueskyConfig")
            .field("handle", &self.handle)
            .field("app_password", &"***")
            .field("pds_url", &self.pds_url)
            .finish()
    }
}

// ── Session ────────────────────────────────────────────────────────

/// Cached AT Protocol session (access JWT + DID)
struct Session {
    access_jwt: String,
    did: String,
}

// ── Bluesky Adapter ─────────────────────────────────────────────────

pub struct BlueskyAdapter {
    config: BlueskyConfig,
    client: reqwest::Client,
    /// Cached session (access_jwt, did)
    session: Arc<Mutex<Option<Session>>>,
    /// Partial §9 fragment sets awaiting their remaining posts.
    ///
    /// Persists across `receive_messages` calls, because a fragmented envelope
    /// arrives as several independent posts that need not land in one poll.
    reassembly: Arc<Mutex<FrameReassemblyStore>>,
}

impl BlueskyAdapter {
    pub fn new(config: BlueskyConfig) -> Self {
        Self {
            config,
            client: reqwest::Client::new(),
            session: Arc::new(Mutex::new(None)),
            reassembly: Arc::new(Mutex::new(FrameReassemblyStore::new())),
        }
    }

    /// Collapse any completed §9 fragment sets among `messages`, passing
    /// everything else through unchanged.
    ///
    /// The receive half of the fragment mode. Once `receive_messages` polls,
    /// it must route fetched posts through here so that fragments become
    /// complete `DOT/1/` envelopes before `canonicalize` sees them. An
    /// incomplete set is held rather than emitted.
    pub fn reassemble_received(
        &self,
        messages: &[RawPlatformMessage],
        now: u64,
    ) -> Vec<RawPlatformMessage> {
        fragment_frame::reassemble_batch(messages, &mut self.reassembly.lock(), now)
    }

    pub fn from_config_bytes(config: &[u8]) -> Result<Self, String> {
        let config: BlueskyConfig =
            serde_json::from_slice(config).map_err(|e| format!("Invalid config: {e}"))?;
        Ok(Self::new(config))
    }

    /// Create or refresh an AT Protocol session.
    async fn ensure_session(&self) -> Result<(), PlatformAdapterError> {
        // Check if we have a valid session
        {
            let guard = self.session.lock();
            if guard.is_some() {
                return Ok(());
            }
        }

        // Create new session
        let url = format!(
            "{}/xrpc/com.atproto.server.createSession",
            self.config.pds_url
        );
        let body = serde_json::json!({
            "identifier": self.config.handle,
            "password": self.config.app_password,
        });

        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| transport_err(format!("Session creation failed: {e}")))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| transport_err(format!("Session parse failed: {e}")))?;

        let access_jwt = resp["accessJwt"]
            .as_str()
            .ok_or_else(|| transport_err("Missing accessJwt"))?
            .to_string();
        let did = resp["did"]
            .as_str()
            .ok_or_else(|| transport_err("Missing did"))?
            .to_string();

        *self.session.lock() = Some(Session { access_jwt, did });

        tracing::info!("Bluesky session created for {}", self.config.handle);
        Ok(())
    }

    pub fn encode_envelope(envelope_bytes: &[u8]) -> String {
        format!(
            "DOT/1/{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(envelope_bytes)
        )
    }

    pub fn decode_envelope(text: &str) -> Result<Vec<u8>, String> {
        let text = text.trim();
        let b64 = text
            .strip_prefix("DOT/1/")
            .ok_or_else(|| "Missing DOT/1/ prefix".to_string())?;
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| format!("Base64 decode error: {e}"))
    }

    pub fn domain_hash(did: &str) -> [u8; 32] {
        let normalized = did.trim().to_lowercase();
        *blake3::hash(format!("bluesky:{}", normalized).as_bytes()).as_bytes()
    }

    pub const PLATFORM_TYPE: u16 = 0x000E;
    pub fn max_payload_bytes() -> usize {
        300
    }
    pub fn rate_limit_per_second() -> u32 {
        1
    }

    /// Post a text to Bluesky.
    async fn post_text(&self, text: &str) -> Result<String, PlatformAdapterError> {
        self.ensure_session().await?;

        // Clone values to avoid holding lock across await
        let (access_jwt, did) = {
            let guard = self.session.lock();
            let session = guard.as_ref().ok_or_else(|| transport_err("No session"))?;
            (session.access_jwt.clone(), session.did.clone())
        };

        let url = format!("{}/xrpc/com.atproto.repo.createRecord", self.config.pds_url);
        let body = serde_json::json!({
            "repo": did,
            "collection": "app.bsky.feed.post",
            "record": {
                "$type": "app.bsky.feed.post",
                "text": text,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            }
        });

        let resp = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", access_jwt))
            .json(&body)
            .send()
            .await
            .map_err(|e| transport_err(format!("Post failed: {e}")))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| transport_err(format!("Post parse failed: {e}")))?;

        let uri = resp["uri"].as_str().unwrap_or("unknown").to_string();
        Ok(uri)
    }
}

fn transport_err(msg: impl Into<String>) -> PlatformAdapterError {
    PlatformAdapterError::Unreachable {
        platform: "bluesky".into(),
        reason: msg.into(),
    }
}

// ── PlatformAdapter ────────────────────────────────────────────────

#[async_trait]
impl PlatformAdapter for BlueskyAdapter {
    async fn send_message(
        &self,
        _domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        _payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        let wire_bytes = envelope.to_wire_bytes();

        // A DOT envelope is a fixed 282 bytes, and its `DOT/1/` frame a fixed
        // 382 characters, against Bluesky's 300-grapheme limit. Posting one
        // frame overshot the limit on every call. The envelope is now split
        // into RFC-0850 §9 fragments sized for the character ceiling.
        //
        // Each fragment is posted as an **ordinary independent post**: no
        // reply-chaining and no thread structure. Only a DOT-aware receiver
        // reassembles them, so the platform's social surface is unchanged and
        // no thread semantics are invented. Reassembly does not depend on the
        // platform preserving any ordering or structure, because §9's frames
        // are self-describing and carry their own index, total and hash.
        let frames = fragment_frame::frame_envelope(
            &wire_bytes,
            envelope.envelope_id,
            Self::max_payload_bytes(),
        )
        .map_err(|e| transport_err(format!("cannot frame envelope for Bluesky: {e:?}")))?;

        let mut last_uri = String::new();
        for frame in &frames {
            last_uri = self.post_text(frame).await?;
        }

        Ok(DeliveryReceipt {
            platform_message_id: last_uri,
            delivered_at: epoch_millis(),
        })
    }

    async fn receive_messages(
        &self,
        _domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
        // TODO: Implement polling of app.bsky.feed.getTimeline
        // For now, return empty (outbound-only)
        //
        // Polling is still unimplemented, so this yields nothing. The
        // reassembly seam is `reassemble_received`: once polling lands it must
        // route the fetched posts through the shared store, so that fragments
        // become complete envelopes before `canonicalize` sees them. Do not
        // emit raw `DOT/F/` frames from here — `canonicalize` parses `DOT/1/`
        // and would reject them with a less specific error.
        Ok(vec![])
    }

    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
        // M-15: `from_wire_bytes` validates STRUCTURE only — a well-formed
        // frame with a forged signature or a mismatched `envelope_id` parses
        // fine. Decoding is factored into a closure bound to a name first,
        // because calling an inline `(|| { .. })()` trips
        // `clippy::redundant_closure_call`.
        let decode = || -> Result<DeterministicEnvelope, PlatformAdapterError> {
            if raw.payload.is_empty() {
                return Err(transport_err("Empty payload"));
            }

            let text = String::from_utf8_lossy(&raw.payload);
            let wire_bytes =
                Self::decode_envelope(&text).map_err(|e| PlatformAdapterError::ApiError {
                    code: 400,
                    message: format!("canonicalize failed: {e}"),
                })?;

            DeterministicEnvelope::from_wire_bytes(&wire_bytes).map_err(|e| {
                PlatformAdapterError::ApiError {
                    code: 400,
                    message: format!("canonicalize failed: {e}"),
                }
            })
        };
        let env = decode()?;
        // Ed25519 named explicitly so this reads as an assumption rather than an
        // accident. CD-6's peer registry binds the key AND names the algorithm
        // it speaks, so this constant goes away when that registry lands.
        env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)
            .map_err(|e| transport_err(format!("envelope verify failed: {e}")))?;
        Ok(env)
    }

    fn capabilities(&self) -> CapabilityReport {
        CapabilityReport {
            max_payload_bytes: Self::max_payload_bytes(),
            // The 300 ceiling is Bluesky's GRAPHEME limit. UNCERTAIN: this
            // adapter's own fragmentation test counts `frame.chars()` (code
            // points), which over-counts relative to graphemes. Settle by
            // replacing the `chars().count()` comparison with a grapheme
            // segmentation and re-measuring.
            max_payload_unit: octo_network::dot::adapters::CeilingUnit::Graphemes,
            supports_fragmentation: true,
            // The adapter encodes §9 frames itself and reassembles them through
            // `reassemble_received`, so the transport is not doing the work —
            // the opposite mechanism, and the narrow R-Frag-4 flag is false.
            supports_native_fragmentation: false,
            supports_encryption: false,
            supports_raw_binary: false,
            rate_limit_per_second: Self::rate_limit_per_second(),
            media_capabilities: Some(MediaCapabilities {
                max_upload_bytes: 976_563, // 1MB image
                supported_mime_types: vec![
                    "image/jpeg".to_string(),
                    "image/png".to_string(),
                    "image/webp".to_string(),
                ],
            }),

            ..Default::default()
        }
    }

    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
        BroadcastDomainId::new(PlatformType::Bluesky, platform_id)
    }

    fn platform_type(&self) -> PlatformType {
        PlatformType::Bluesky
    }

    fn self_handle(&self) -> Option<String> {
        let guard = self.session.lock();
        guard.as_ref().map(|s| s.did.clone())
    }

    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        *self.session.lock() = None;
        Ok(())
    }

    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        // Try to create/refresh session
        self.ensure_session().await
    }

    async fn upload_media(
        &self,
        _filename: &str,
        data: &[u8],
        mime_type: &str,
    ) -> Result<String, PlatformAdapterError> {
        self.ensure_session().await?;
        let (access_jwt, _did) = {
            let guard = self.session.lock();
            let session = guard.as_ref().ok_or_else(|| transport_err("No session"))?;
            (session.access_jwt.clone(), session.did.clone())
        };
        let url = format!("{}/xrpc/com.atproto.repo.uploadBlob", self.config.pds_url);
        let resp = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", access_jwt))
            .header("Content-Type", mime_type)
            .body(data.to_vec())
            .send()
            .await
            .map_err(|e| transport_err(format!("Upload failed: {e}")))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| transport_err(format!("Parse: {e}")))?;
        let blob_ref = resp["blob"]["ref"]["$link"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        Ok(blob_ref)
    }
    async fn download_media(&self, blob_ref: &str) -> Result<Vec<u8>, PlatformAdapterError> {
        // Download blob via AT Protocol sync.getBlob
        let url = format!(
            "{}/xrpc/com.atproto.sync.getBlob?did={}&cid={}",
            self.config.pds_url,
            self.session
                .lock()
                .as_ref()
                .map(|s| s.did.clone())
                .unwrap_or_default(),
            blob_ref
        );
        let bytes = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| transport_err(format!("Download failed: {e}")))?
            .bytes()
            .await
            .map_err(|e| transport_err(format!("Download read: {e}")))?;
        Ok(bytes.to_vec())
    }
}

fn epoch_millis() -> u64 {
    // Wall-clock read delegated to the canonical clock.
    octo_time::wall::SystemClock.unix_millis()
}

// ── Plugin ABI ─────────────────────────────────────────────────────

#[no_mangle]
pub extern "C" fn adapter_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn platform_type() -> u16 {
    0x000E
}

/// Create adapter instance from JSON config bytes.
///
/// # Safety
///
/// `config` must point to a valid buffer of at least `config_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn create_adapter(config: *const u8, config_len: usize) -> *mut () {
    if config.is_null() || config_len == 0 {
        return std::ptr::null_mut();
    }
    let bytes = std::slice::from_raw_parts(config, config_len);
    match BlueskyAdapter::from_config_bytes(bytes) {
        Ok(a) => Box::into_raw(Box::new(a)) as *mut (),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Destroy adapter instance.
///
/// # Safety
///
/// `adapter` must be a pointer previously returned by `create_adapter`.
#[no_mangle]
pub unsafe extern "C" fn destroy_adapter(adapter: *mut ()) {
    if !adapter.is_null() {
        let _ = Box::from_raw(adapter as *mut BlueskyAdapter);
    }
}

// ── Tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// The unfragmented `DOT/1/` frame is still 382 characters, which is why
    /// the fragment path exists. Bluesky's 300-grapheme limit is a real
    /// platform limit and is unchanged — the adapter's wire form is what used
    /// to overshoot it.
    #[test]
    fn the_unfragmented_frame_exceeds_the_declared_character_ceiling() {
        let wire = DeterministicEnvelope::default().to_wire_bytes();
        assert_eq!(wire.len(), 282, "the DOT envelope wire length is fixed");

        let frame = BlueskyAdapter::encode_envelope(&wire);
        // 282 = 3 x 94, so base64 is exactly 376 chars with no padding.
        assert_eq!(frame.len(), 382, "the DOT/1/ frame is a fixed 382 chars");

        assert!(
            frame.chars().count() > BlueskyAdapter::max_payload_bytes(),
            "the frame is {} chars but Bluesky declares {}, so it cannot be \
             posted whole",
            frame.chars().count(),
            BlueskyAdapter::max_payload_bytes()
        );
    }

    fn test_adapter() -> BlueskyAdapter {
        BlueskyAdapter::new(BlueskyConfig {
            handle: "alice.bsky.social".into(),
            app_password: "test-password".into(),
            pds_url: "https://bsky.social".into(),
        })
    }

    /// The send and receive halves together: every frame the send path builds
    /// fits Bluesky's character ceiling, and feeding those frames back through
    /// the receive seam reassembles the original envelope as a `DOT/1/`
    /// message that `canonicalize` can parse.
    #[test]
    fn frames_fit_the_ceiling_and_reassemble_to_the_envelope() {
        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();

        let frames = fragment_frame::frame_envelope(
            &wire,
            env.envelope_id,
            BlueskyAdapter::max_payload_bytes(),
        )
        .unwrap();
        assert!(frames.len() >= 2, "a 382-char frame cannot fit 300 chars");

        for frame in &frames {
            assert!(
                frame.chars().count() <= BlueskyAdapter::max_payload_bytes(),
                "frame is {} chars, over Bluesky's {}",
                frame.chars().count(),
                BlueskyAdapter::max_payload_bytes()
            );
        }

        // Each fragment arrives as an ordinary independent post.
        let messages: Vec<RawPlatformMessage> = frames
            .iter()
            .map(|f| RawPlatformMessage {
                platform_id: "post".into(),
                payload: f.clone().into_bytes(),
                metadata: Default::default(),
            })
            .collect();

        let out = test_adapter().reassemble_received(&messages, 0);
        assert_eq!(out.len(), 1, "fragments collapse into one message");

        let text = String::from_utf8(out[0].payload.clone()).unwrap();
        assert!(
            text.starts_with("DOT/1/"),
            "canonicalize parses DOT/1/, got {text}"
        );
        assert_eq!(
            BlueskyAdapter::decode_envelope(&text).unwrap(),
            wire,
            "the reassembled message must carry the original envelope"
        );
    }

    /// An incomplete set must be held, not emitted: a `DOT/F/` frame reaching
    /// `canonicalize` would fail there with a less specific error.
    #[test]
    fn an_incomplete_fragment_set_is_held_back() {
        let env = DeterministicEnvelope::default();
        let frames =
            fragment_frame::frame_envelope(&env.to_wire_bytes(), env.envelope_id, 300).unwrap();

        let messages = vec![RawPlatformMessage {
            platform_id: "post".into(),
            payload: frames[0].clone().into_bytes(),
            metadata: Default::default(),
        }];

        assert!(
            test_adapter().reassemble_received(&messages, 0).is_empty(),
            "one fragment of several must not reach canonicalize"
        );
    }

    #[test]
    fn test_domain_hash_deterministic() {
        let h1 = BlueskyAdapter::domain_hash("did:plc:abc123");
        let h2 = BlueskyAdapter::domain_hash("did:plc:abc123");
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_domain_hash_normalized() {
        assert_eq!(
            BlueskyAdapter::domain_hash("DID:PLC:ABC123"),
            BlueskyAdapter::domain_hash("  did:plc:abc123  ")
        );
    }

    #[test]
    fn test_encode_decode_envelope() {
        let original = b"test bluesky envelope";
        let encoded = BlueskyAdapter::encode_envelope(original);
        assert!(encoded.starts_with("DOT/1/"));
        let decoded = BlueskyAdapter::decode_envelope(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_platform_type() {
        assert_eq!(BlueskyAdapter::PLATFORM_TYPE, 0x000E);
    }

    #[test]
    fn test_abi_exports() {
        assert_eq!(adapter_version(), 1);
        assert_eq!(platform_type(), 0x000E);
    }

    #[test]
    fn test_capabilities() {
        let config = BlueskyConfig {
            handle: "test.bsky.social".into(),
            app_password: "test".into(),
            pds_url: "https://bsky.social".into(),
        };
        let adapter = BlueskyAdapter::new(config);
        let caps = adapter.capabilities();
        assert_eq!(caps.max_payload_bytes, 300);
        assert!(caps.supports_fragmentation);
        assert!(!caps.supports_encryption);
        assert_eq!(caps.rate_limit_per_second, 1);
        assert!(caps.media_capabilities.is_some());
    }

    #[test]
    fn test_decode_missing_prefix() {
        assert!(BlueskyAdapter::decode_envelope("hello").is_err());
    }

    #[test]
    fn test_decode_invalid_base64() {
        assert!(BlueskyAdapter::decode_envelope("DOT/1/!!!invalid!!!").is_err());
    }

    #[test]
    fn test_self_handle_none_initially() {
        let config = BlueskyConfig {
            handle: "test.bsky.social".into(),
            app_password: "test".into(),
            pds_url: "https://bsky.social".into(),
        };
        let adapter = BlueskyAdapter::new(config);
        assert!(adapter.self_handle().is_none());
    }

    #[test]
    fn test_config_from_json() {
        let json = serde_json::json!({
            "handle": "alice.bsky.social",
            "app_password": "xxxx-xxxx-xxxx-xxxx",
            "pds_url": "https://bsky.social"
        });
        let adapter =
            BlueskyAdapter::from_config_bytes(serde_json::to_vec(&json).unwrap().as_slice())
                .unwrap();
        assert_eq!(adapter.config.handle, "alice.bsky.social");
    }

    #[test]
    fn test_config_default_pds_url() {
        let json = serde_json::json!({
            "handle": "alice.bsky.social",
            "app_password": "xxxx"
        });
        let adapter =
            BlueskyAdapter::from_config_bytes(serde_json::to_vec(&json).unwrap().as_slice())
                .unwrap();
        assert_eq!(adapter.config.pds_url, "https://bsky.social");
    }
}
