//! Discord Webhook adapter for DOT (RFC-0850 S8.1, PlatformType::Discord)
//!
//! This adapter exports C ABI functions (`adapter_version`, `platform_type`,
//! `create_adapter`, `destroy_adapter`) for dynamic loading as a cdylib plugin.
//!
//! **Design note:** The adapter is a standalone HTTP client and does NOT
//! implement the `PlatformAdapter` trait directly. A future `FfiAdapter`
//! wrapper in `octo-network` will bridge the C ABI to `PlatformAdapter` when
//! the adapter is loaded as a plugin. This separation keeps the adapter crate
//! free of `octo-network` dependencies.
//!
//! ## Configuration
//!
//! ```json
//! {
//!   "bot_token": "Bot xxx",
//!   "webhook_url": "https://discord.com/api/webhooks/xxx/yyy",
//!   "guild_id": "123456789",
//!   "channels": ["987654321"]
//! }
//! ```

// Clippy `[disallowed-methods]` allowlist: this is a messaging-platform
// adapter (NOT an LLM model provider). The cipherocto capability
// token boundary lives at `quota-router-core/src/egress/`; this
// adapter talks to its own platform API using platform-issued
// credentials.
#![allow(clippy::disallowed_methods)]

use base64::Engine;
use serde::Deserialize;

/// Per-channel webhook configuration (R18).
///
/// Discord webhooks are channel-specific (each webhook posts to one
/// channel). To support multiple "groups" on a single `DiscordAdapter`,
/// configure one `ChannelWebhook` per channel_id.
#[derive(Clone, Debug, Deserialize, serde::Serialize)]
pub struct ChannelWebhook {
    /// Discord channel ID (snowflake).
    pub channel_id: String,
    /// Webhook URL for this channel.
    pub webhook_url: String,
}

/// Discord adapter configuration.
#[derive(Clone, Deserialize, serde::Serialize)]
pub struct DiscordConfig {
    /// Discord bot token (for receiving via Gateway)
    #[serde(skip_serializing)]
    pub bot_token: String,
    /// Webhook URL for sending (legacy single-channel config).
    ///
    /// R18: kept for backward compatibility. If `channel_webhooks` is also
    /// set, `send_envelope` uses the per-channel lookup. If only
    /// `webhook_url` is set, every send goes to this one webhook and the
    /// domain parameter is ignored (legacy behaviour).
    pub webhook_url: String,
    /// Guild (server) ID
    pub guild_id: String,
    /// Channel IDs to monitor
    pub channels: Vec<String>,
    /// Per-channel webhook configuration (R18).
    ///
    /// Keyed by channel_id. When present, `send_envelope` looks up the
    /// right webhook by domain hash, so a single adapter can serve multiple
    /// groups. Defaults to empty; legacy configs (only `webhook_url`) keep
    /// the original single-webhook behaviour.
    #[serde(default)]
    pub channel_webhooks: Vec<ChannelWebhook>,
}

impl std::fmt::Debug for DiscordConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted = if self.bot_token.len() > 8 {
            format!("{}***", &self.bot_token[..8])
        } else {
            "***".to_string()
        };
        f.debug_struct("DiscordConfig")
            .field("bot_token", &redacted)
            .field("webhook_url", &"<redacted>")
            .field("guild_id", &self.guild_id)
            .field("channels", &self.channels)
            .field(
                "channel_webhooks",
                &format!("<{} entries>", self.channel_webhooks.len()),
            )
            .finish()
    }
}

/// Discord adapter client.
pub struct DiscordAdapter {
    config: DiscordConfig,
    client: reqwest::Client,
}

impl DiscordAdapter {
    /// Create a new Discord adapter from config.
    pub fn new(config: DiscordConfig) -> Self {
        Self {
            config,
            client: reqwest::Client::new(),
        }
    }

    /// Create from JSON config bytes (used by plugin ABI).
    pub fn from_config_bytes(config: &[u8]) -> Result<Self, String> {
        let config: DiscordConfig =
            serde_json::from_slice(config).map_err(|e| format!("Invalid config: {}", e))?;
        Ok(Self::new(config))
    }

    /// Send a message via Discord webhook for a specific URL.
    pub async fn send_webhook_message_to(
        &self,
        webhook_url: &str,
        content: &str,
    ) -> Result<DiscordMessage, String> {
        let body = serde_json::json!({ "content": content });

        let resp = self
            .client
            .post(webhook_url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("HTTP error: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Discord API error {}: {}", status, body));
        }

        resp.json()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    /// Send a file attachment via Discord webhook for a specific URL.
    pub async fn send_webhook_file_to(
        &self,
        webhook_url: &str,
        filename: &str,
        data: &[u8],
    ) -> Result<DiscordMessage, String> {
        let file_part = reqwest::multipart::Part::bytes(data.to_vec())
            .file_name(filename.to_string())
            .mime_str("application/octet-stream")
            .map_err(|e| format!("MIME error: {}", e))?;

        let form = reqwest::multipart::Form::new().part("file", file_part);

        let resp = self
            .client
            .post(webhook_url)
            .multipart(form)
            .send()
            .await
            .map_err(|e| format!("HTTP error: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Discord API error {}: {}", status, body));
        }

        resp.json()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    /// Look up the webhook URL for a domain. Returns the per-channel
    /// webhook URL if one is registered for the channel matching the
    /// domain hash; otherwise falls back to the legacy `webhook_url` if
    /// no per-channel webhooks are configured.
    fn webhook_url_for_domain(&self, domain: &BroadcastDomainId) -> Option<String> {
        for cw in &self.config.channel_webhooks {
            if Self::domain_hash(&cw.channel_id) == domain.domain_hash {
                return Some(cw.webhook_url.clone());
            }
        }
        if self.config.channel_webhooks.is_empty() {
            Some(self.config.webhook_url.clone())
        } else {
            None
        }
    }

    /// Send a message via Discord webhook.
    pub async fn send_webhook_message(&self, content: &str) -> Result<DiscordMessage, String> {
        self.send_webhook_message_to(&self.config.webhook_url, content)
            .await
    }

    /// Send a file attachment via Discord webhook.
    pub async fn send_webhook_file(
        &self,
        filename: &str,
        data: &[u8],
    ) -> Result<DiscordMessage, String> {
        self.send_webhook_file_to(&self.config.webhook_url, filename, data)
            .await
    }

    /// Get messages from a Discord channel (requires bot token).
    pub async fn get_channel_messages(
        &self,
        channel_id: &str,
        limit: u32,
    ) -> Result<Vec<DiscordMessage>, String> {
        let url = format!(
            "https://discord.com/api/v10/channels/{}/messages?limit={}",
            channel_id, limit
        );

        let resp = self
            .client
            .get(&url)
            .header("Authorization", format!("Bot {}", self.config.bot_token))
            .send()
            .await
            .map_err(|e| format!("HTTP error: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Discord API error {}: {}", status, body));
        }

        resp.json()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    /// Encode an envelope as base64 with DOT prefix.
    pub fn encode_envelope(envelope_bytes: &[u8]) -> String {
        format!(
            "DOT/1/{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(envelope_bytes)
        )
    }

    /// Decode a DOT-prefixed base64 envelope.
    pub fn decode_envelope(text: &str) -> Result<Vec<u8>, String> {
        let text = text.trim();
        let b64 = text
            .strip_prefix("DOT/1/")
            .ok_or_else(|| "Missing DOT/1/ prefix".to_string())?;
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| format!("Base64 decode error: {}", e))
    }

    /// Compute domain hash for a Discord channel ID.
    ///
    /// Hash input includes platform prefix per RFC-0850 S3.1:
    /// `BLAKE3-256("discord:{channel_id}")`
    pub fn domain_hash(channel_id: &str) -> [u8; 32] {
        let normalized = channel_id.trim().to_lowercase();
        *blake3::hash(format!("discord:{}", normalized).as_bytes()).as_bytes()
    }

    /// Platform type constant (0x0002 = Discord).
    ///
    /// Corresponds to `PlatformType::Discord` in `octo-network::dot::domain`.
    pub const PLATFORM_TYPE: u16 = 0x0002;

    /// Maximum payload bytes per message (Discord limit).
    pub fn max_payload_bytes() -> usize {
        2000
    }

    /// Rate limit: messages per second per channel.
    pub fn rate_limit_per_second() -> u32 {
        5
    }
}

// --- PlatformAdapter trait implementation ---

use async_trait::async_trait;
use octo_network::dot::adapters::{
    CapabilityReport, DeliveryReceipt, PlatformAdapter, RawPlatformMessage,
};
use octo_network::dot::domain::{BroadcastDomainId, PlatformType};
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;

fn transport_err(msg: impl Into<String>) -> PlatformAdapterError {
    PlatformAdapterError::Unreachable {
        platform: "discord".to_string(),
        reason: msg.into(),
    }
}

#[async_trait]
impl PlatformAdapter for DiscordAdapter {
    async fn send_message(
        &self,
        domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        _payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        let wire_bytes = envelope.to_wire_bytes();
        let encoded = Self::encode_envelope(&wire_bytes);

        // R18 fix: look up the per-channel webhook URL by domain hash. Falls
        // back to the legacy single-webhook config if `channel_webhooks`
        // is empty. Previously this method ignored the domain and always
        // sent to `self.config.webhook_url`.
        let webhook_url = self.webhook_url_for_domain(domain).ok_or_else(|| {
            transport_err(format!(
                "No channel webhook registered for domain {:?}",
                domain.domain_hash
            ))
        })?;

        // Retry with exponential backoff (ZeroClaw pattern)
        let retry_cfg = octo_network::dot::adapters::backoff::RetryConfig::default();
        let mut last_err = String::new();

        for attempt in 0..=retry_cfg.max_retries {
            let result = if wire_bytes.len() > Self::max_payload_bytes() {
                self.send_webhook_file_to(&webhook_url, "envelope.bin", &wire_bytes)
                    .await
            } else {
                self.send_webhook_message_to(&webhook_url, &encoded).await
            };

            match result {
                Ok(msg) => {
                    return Ok(DeliveryReceipt {
                        platform_message_id: msg.id,
                        delivered_at: 0,
                    });
                }
                Err(e) => {
                    last_err = e.clone();
                    if (e.contains("429") || e.contains("rate limit"))
                        & retry_cfg.should_retry(attempt)
                    {
                        let delay = retry_cfg.delay_for_attempt(attempt);
                        tokio::time::sleep(delay).await;
                        continue;
                    }
                    return Err(transport_err(e));
                }
            }
        }
        Err(transport_err(format!("Retries exhausted: {}", last_err)))
    }

    async fn receive_messages(
        &self,
        _domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
        let messages = match self.config.channels.first() {
            Some(ch) => self
                .get_channel_messages(ch, 10)
                .await
                .map_err(transport_err)?,
            None => Vec::new(),
        };

        let mut result = Vec::new();
        for msg in messages {
            if let Ok(payload) = Self::decode_envelope(&msg.content) {
                let mut metadata = std::collections::BTreeMap::new();
                metadata.insert("channel_id".to_string(), msg.channel_id.clone());
                metadata.insert("message_id".to_string(), msg.id.clone());
                result.push(RawPlatformMessage {
                    platform_id: msg.id,
                    payload,
                    metadata,
                });
            }
        }
        Ok(result)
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
            // payload contains full wire bytes from decode_envelope() in receive_messages()
            DeterministicEnvelope::from_wire_bytes(&raw.payload).map_err(|e| {
                PlatformAdapterError::ApiError {
                    code: 400,
                    message: format!("canonicalize failed: {}", e),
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
            // Discord caps a message at 2,000 characters (4,000 with Nitro).
            // UNCERTAIN whether Discord counts code points or UTF-16 units;
            // settle by sending an astral-plane emoji sequence and observing
            // where the API rejects it.
            max_payload_unit: octo_network::dot::adapters::CeilingUnit::Chars,
            supports_fragmentation: true,
            // The broad flag is carried by native media upload, not by the
            // transport: Discord does not split or reassemble an oversized
            // payload for this adapter, so the narrow R-Frag-4 flag is false.
            supports_native_fragmentation: false,
            supports_encryption: false,
            supports_raw_binary: false,
            rate_limit_per_second: Self::rate_limit_per_second(),
            media_capabilities: Some(octo_network::dot::adapters::MediaCapabilities {
                max_upload_bytes: 25 * 1024 * 1024, // 25MB
                supported_mime_types: vec![
                    "image/jpeg".into(),
                    "image/png".into(),
                    "image/gif".into(),
                    "video/mp4".into(),
                    "audio/mpeg".into(),
                    "application/pdf".into(),
                    "application/octet-stream".into(),
                ],
            }),

            ..Default::default()
        }
    }

    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
        BroadcastDomainId::new(PlatformType::Discord, platform_id)
    }

    fn platform_type(&self) -> PlatformType {
        PlatformType::Discord
    }

    fn self_handle(&self) -> Option<String> {
        // Discord bot ID is extracted from the bot token (format: "BOT_TOKEN" or "Bot TOKEN")
        // For self-loop prevention, the gateway should decode the bot user ID from the token.
        // Placeholder: return None until gateway integration populates this.
        None
    }

    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        Ok(())
    }

    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        // Verify webhook is still valid by checking Discord API
        let timeout = std::time::Duration::from_secs(5);
        match tokio::time::timeout(timeout, self.send_webhook_message("health")).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(transport_err(format!("Health check failed: {}", e))),
            Err(_) => Err(transport_err("Health check timed out after 5s")),
        }
    }

    async fn upload_media(
        &self,
        filename: &str,
        data: &[u8],
        mime_type: &str,
    ) -> Result<String, PlatformAdapterError> {
        // Upload via webhook as file attachment
        let webhook_url = &self.config.webhook_url;

        let file_part = reqwest::multipart::Part::bytes(data.to_vec())
            .file_name(filename.to_string())
            .mime_str(mime_type)
            .map_err(|e| transport_err(format!("MIME error: {e}")))?;

        let form = reqwest::multipart::Form::new()
            .part("file", file_part)
            .text("content", "DOT media upload");

        let resp = self
            .client
            .post(webhook_url)
            .multipart(form)
            .send()
            .await
            .map_err(|e| transport_err(format!("Upload failed: {e}")))?
            .json::<serde_json::Value>()
            .await
            .map_err(|e| transport_err(format!("Response parse: {e}")))?;

        let msg_id = resp["id"].as_str().unwrap_or("unknown").to_string();
        Ok(msg_id)
    }

    async fn download_media(&self, message_id: &str) -> Result<Vec<u8>, PlatformAdapterError> {
        // Discord attachment URLs can be retrieved from the message payload
        // message_id is expected to be an attachment URL from the webhook response
        if message_id.starts_with("https://") {
            let bytes = self
                .client
                .get(message_id)
                .send()
                .await
                .map_err(|e| transport_err(format!("Download failed: {e}")))?
                .bytes()
                .await
                .map_err(|e| transport_err(format!("Download read: {e}")))?;
            Ok(bytes.to_vec())
        } else {
            Err(transport_err(format!(
                "Invalid attachment URL: {message_id}"
            )))
        }
    }
}

// --- Discord API types ---

#[derive(Debug, Clone, Deserialize)]
pub struct DiscordMessage {
    pub id: String,
    pub channel_id: String,
    pub content: String,
    pub author: Option<DiscordUser>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DiscordUser {
    pub id: String,
    pub username: String,
    pub bot: Option<bool>,
}

// --- Plugin ABI exports (for cdylib loading) ---

#[no_mangle]
pub extern "C" fn adapter_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn platform_type() -> u16 {
    0x0002 // Discord
}

#[no_mangle]
/// # Safety
/// `config` must point to a valid buffer of at least `len` bytes.
pub unsafe extern "C" fn create_adapter(config: *const u8, config_len: usize) -> *mut () {
    if config.is_null() || config_len == 0 {
        return std::ptr::null_mut();
    }

    let config_bytes = std::slice::from_raw_parts(config, config_len);
    match DiscordAdapter::from_config_bytes(config_bytes) {
        Ok(adapter) => Box::into_raw(Box::new(adapter)) as *mut (),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
/// # Safety
/// `ptr` must be a pointer previously returned by `create_adapter`.
pub unsafe extern "C" fn destroy_adapter(adapter: *mut ()) {
    if !adapter.is_null() {
        let _ = Box::from_raw(adapter as *mut DiscordAdapter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_decode_envelope() {
        let original = b"test envelope data";
        let encoded = DiscordAdapter::encode_envelope(original);
        assert!(encoded.starts_with("DOT/1/"));
        let decoded = DiscordAdapter::decode_envelope(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_domain_hash_deterministic() {
        let h1 = DiscordAdapter::domain_hash("987654321");
        let h2 = DiscordAdapter::domain_hash("987654321");
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_domain_hash_normalized() {
        let h1 = DiscordAdapter::domain_hash("987654321");
        let h2 = DiscordAdapter::domain_hash("  987654321  ");
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_platform_type() {
        assert_eq!(DiscordAdapter::PLATFORM_TYPE, 0x0002);
    }

    #[test]
    fn test_abi_exports() {
        assert_eq!(adapter_version(), 1);
        assert_eq!(platform_type(), 0x0002);
    }

    #[test]
    fn test_config_from_json() {
        let config = serde_json::json!({
            "bot_token": "Bot test",
            "webhook_url": "https://discord.com/api/webhooks/123/abc",
            "guild_id": "111",
            "channels": ["222"]
        });
        let adapter =
            DiscordAdapter::from_config_bytes(serde_json::to_vec(&config).unwrap().as_slice())
                .unwrap();
        assert_eq!(adapter.config.bot_token, "Bot test");
        assert_eq!(adapter.config.channels.len(), 1);
    }

    #[test]
    fn test_max_payload() {
        assert_eq!(DiscordAdapter::max_payload_bytes(), 2000);
        assert_eq!(DiscordAdapter::rate_limit_per_second(), 5);
    }

    #[test]
    fn test_encode_decode_roundtrip() {
        let data = vec![0u8; 256];
        let encoded = DiscordAdapter::encode_envelope(&data);
        let decoded = DiscordAdapter::decode_envelope(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_decode_invalid() {
        assert!(DiscordAdapter::decode_envelope("NOTDOT/1/abc").is_err());
        assert!(DiscordAdapter::decode_envelope("DOT/1/!!!invalid!!!").is_err());
    }

    // R18: per-domain webhook lookup
    fn test_adapter_with_channel_webhooks(channels: Vec<ChannelWebhook>) -> DiscordAdapter {
        let config = DiscordConfig {
            bot_token: "Bot test".into(),
            webhook_url: "https://discord.com/api/webhooks/legacy/abc".into(),
            guild_id: "111".into(),
            channels: channels.iter().map(|c| c.channel_id.clone()).collect(),
            channel_webhooks: channels,
        };
        DiscordAdapter::new(config)
    }

    #[test]
    fn test_webhook_url_for_domain_falls_back_to_legacy() {
        // No per-channel webhooks configured → use legacy `webhook_url`.
        let adapter = test_adapter_with_channel_webhooks(vec![]);
        let domain = BroadcastDomainId {
            platform_type: PlatformType::Discord as u16,
            domain_hash: DiscordAdapter::domain_hash("222"),
        };
        assert_eq!(
            adapter.webhook_url_for_domain(&domain).as_deref(),
            Some("https://discord.com/api/webhooks/legacy/abc")
        );
    }

    #[test]
    fn test_webhook_url_for_domain_picks_matching_channel() {
        // Two per-channel webhooks; the lookup should pick the one whose
        // channel_id hashes to the requested domain.
        let adapter = test_adapter_with_channel_webhooks(vec![
            ChannelWebhook {
                channel_id: "111".into(),
                webhook_url: "https://discord.com/api/webhooks/111/aaa".into(),
            },
            ChannelWebhook {
                channel_id: "222".into(),
                webhook_url: "https://discord.com/api/webhooks/222/bbb".into(),
            },
        ]);
        let domain_222 = BroadcastDomainId {
            platform_type: PlatformType::Discord as u16,
            domain_hash: DiscordAdapter::domain_hash("222"),
        };
        assert_eq!(
            adapter.webhook_url_for_domain(&domain_222).as_deref(),
            Some("https://discord.com/api/webhooks/222/bbb")
        );
    }

    #[test]
    fn test_webhook_url_for_domain_returns_none_when_no_match() {
        // Per-channel webhooks configured but none match the domain.
        let adapter = test_adapter_with_channel_webhooks(vec![ChannelWebhook {
            channel_id: "111".into(),
            webhook_url: "https://discord.com/api/webhooks/111/aaa".into(),
        }]);
        let domain_unknown = BroadcastDomainId {
            platform_type: PlatformType::Discord as u16,
            domain_hash: DiscordAdapter::domain_hash("999"),
        };
        assert_eq!(adapter.webhook_url_for_domain(&domain_unknown), None);
    }

    #[test]
    fn test_config_parses_channel_webhooks() {
        let config = serde_json::json!({
            "bot_token": "Bot test",
            "webhook_url": "https://discord.com/api/webhooks/legacy/abc",
            "guild_id": "111",
            "channels": ["222", "333"],
            "channel_webhooks": [
                { "channel_id": "222", "webhook_url": "https://discord.com/api/webhooks/222/aaa" },
                { "channel_id": "333", "webhook_url": "https://discord.com/api/webhooks/333/bbb" }
            ]
        });
        let adapter =
            DiscordAdapter::from_config_bytes(serde_json::to_vec(&config).unwrap().as_slice())
                .unwrap();
        assert_eq!(adapter.config.channel_webhooks.len(), 2);
        assert_eq!(adapter.config.channel_webhooks[0].channel_id, "222");
        assert_eq!(
            adapter.config.channel_webhooks[1].webhook_url,
            "https://discord.com/api/webhooks/333/bbb"
        );
    }
}
