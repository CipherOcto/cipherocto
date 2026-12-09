//! PlatformAdapter impl (preserved contract).
//! Mission AC line 128: "Implements PlatformAdapter trait with all methods (6 required + 6 optional)"
//!
//! All 12 methods implemented; the 6 optional methods all override the default.

use async_trait::async_trait;
use octo_network::dot::adapters::backoff::{default_backoff, RetryConfig};
use octo_network::dot::adapters::{
    CapabilityReport, DeliveryReceipt, MediaCapabilities, PlatformAdapter, RawPlatformMessage,
};
use octo_network::dot::domain::{BroadcastDomainId, PlatformType};
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::time::Duration;

use crate::client::TelegramClient;
use crate::config::TelegramConfig;
use crate::envelope;
use crate::self_handle::SelfHandle;
use base64::{engine::general_purpose::STANDARD, Engine as _};

pub struct TelegramAdapter<C: TelegramClient> {
    pub config: TelegramConfig,
    pub client: C,
    self_handle: SelfHandle,
    /// Optional pin on the peer this adapter will accept (CRYPTO-C1).
    /// `canonicalize` always verifies an inbound envelope against its own
    /// `source_peer`; when this is `Some(pk)`, an otherwise-valid envelope
    /// whose `source_peer` is not `pk` is refused as well. `None` means no
    /// pin — self-consistent frames from any peer are accepted, which is
    /// strictly weaker but no longer unauthenticated.
    verifying_key: Option<[u8; 32]>,
    /// Maps domain_hash → chat_id for send Envelope routing.
    /// Auto-populated by `domain_id()` so send_envelope can route correctly.
    /// CancellationToken for cooperative cancellation in with_retry (CR-H4).
    cancel: tokio_util::sync::CancellationToken,
    /// Uses BTreeMap (not HashMap) so iteration order is deterministic — see
    /// H6 in octo-adapter-telegram-adversarial-review-r2.md.
    ///
    /// PERF-H1/H2: This RwLock is `parking_lot::RwLock` (migrated from
    /// std::sync). The R8 audit flagged lock contention in hot paths.
    /// After analysis, this is already optimal for the current architecture:
    /// - **Reads** (send_envelope, receive_messages, health_check) are
    ///   concurrent and lock-free with parking_lot — multiple readers never
    ///   block each other.
    /// - **Writes** (domain_id, register_domain) are rare — domain
    ///   registration happens once per chat at startup, not on the hot path.
    ///   A write blocks readers for <1µs (BTreeMap insert of 32-byte key).
    /// - The map is **small** (typically 1-10 domains), so iteration under
    ///   the lock is negligible.
    /// - A concurrent map (DashMap, etc.) would add a dependency for no
    ///   measurable gain — the contention window is already sub-microsecond.
    ///
    /// If profiling shows contention here, the next step is to make
    /// `domain_id()` populate the map once at construction time (moving
    /// writes out of the hot path entirely), but this is premature until
    /// measured.
    domain_chat_ids: RwLock<BTreeMap<[u8; 32], String>>,
    /// Retry policy for transient failures (rate limits, transient TDLib errors).
    retry_config: RetryConfig,
}

impl<C: TelegramClient> TelegramAdapter<C> {
    /// M6/M2: decode and validate the verifying_key pin. Returns `None` when no
    /// key is configured (no pin) or when the key is malformed.
    ///
    /// M2: logs at error level instead of panicking on misconfigured keys, so
    /// deployments don't crash at startup. A malformed pin degrades to *no
    /// pin* — the envelope is still verified against its own `source_peer` in
    /// `canonicalize`, so nothing becomes unauthenticated — but the operator
    /// loses the narrowing they asked for, which is why this is logged at
    /// error level rather than swallowed.
    fn decode_verifying_key(config: &TelegramConfig) -> Option<[u8; 32]> {
        match config.verifying_key.as_ref() {
            None => None,
            Some(b64) => {
                let decoded = match STANDARD.decode(b64) {
                    Ok(d) => d,
                    Err(e) => {
                        tracing::error!(error = %e, "verifying_key: base64 decode failed, pin disabled");
                        return None;
                    }
                };
                if decoded.len() != 32 {
                    tracing::error!(
                        key_len = decoded.len(),
                        "verifying_key: expected 32 bytes, got {}, pin disabled",
                        decoded.len()
                    );
                    return None;
                }
                let mut buf = [0u8; 32];
                buf.copy_from_slice(&decoded);
                Some(buf)
            }
        }
    }

    pub fn new(config: TelegramConfig, client: C) -> Self {
        let verifying_key = Self::decode_verifying_key(&config);
        Self {
            config,
            client,
            self_handle: SelfHandle::new(),
            verifying_key,
            cancel: tokio_util::sync::CancellationToken::new(),
            domain_chat_ids: RwLock::new(BTreeMap::new()),
            retry_config: RetryConfig::default(),
        }
    }

    /// H8: build an adapter that shares a `SelfHandle` with the underlying
    /// client. This is the production path: the real TDLib client populates
    /// its `SelfHandle` from `get_me` on `Ready`, and the adapter reads
    /// from that same instance via Arc. Mocks/tests can use this to wire
    /// a pre-configured handle without re-fetching. `SelfHandle` is
    /// cheaply cloneable (`Arc<Mutex<...>>`).
    pub fn with_self_handle(config: TelegramConfig, client: C, self_handle: SelfHandle) -> Self {
        let verifying_key = Self::decode_verifying_key(&config);
        Self {
            config,
            client,
            self_handle,
            verifying_key,
            cancel: tokio_util::sync::CancellationToken::new(),
            domain_chat_ids: RwLock::new(BTreeMap::new()),
            retry_config: RetryConfig::default(),
        }
    }

    /// Build an adapter with a custom retry policy (for tests / tuning).
    pub fn with_retry_config(config: TelegramConfig, client: C, retry_config: RetryConfig) -> Self {
        let verifying_key = Self::decode_verifying_key(&config);
        Self {
            config,
            client,
            self_handle: SelfHandle::new(),
            verifying_key,
            cancel: tokio_util::sync::CancellationToken::new(),
            domain_chat_ids: RwLock::new(BTreeMap::new()),
            retry_config,
        }
    }

    /// Cache the bot username for self-loop prevention. Real impl: calls getMe.
    ///
    /// **Deprecated:** call `set_identity(user_id, username)` instead, or pair
    /// with `set_self_user_id`. Calling this alone (without `set_self_user_id`)
    /// is a no-op that silently disables self-loop prevention.
    #[deprecated(
        since = "0.2.0",
        note = "use set_identity() or pair with set_self_user_id()"
    )]
    pub fn set_bot_username(&self, username: String) {
        self.self_handle.set_username(username);
    }

    /// Cache the bot's numeric user_id (TDLib `get_me` result).
    pub fn set_self_user_id(&self, user_id: i64) {
        self.self_handle.set_user_id(user_id);
    }
}

/// R5 error-prop-C1, H3: map `TelegramError` to `PlatformAdapterError` preserving
/// the structured discriminant so the caller/gateway can distinguish transport
/// failures from user errors and API errors.
impl From<crate::error::TelegramError> for PlatformAdapterError {
    fn from(e: crate::error::TelegramError) -> Self {
        use crate::error::TelegramError;
        match e {
            // Recoverable — the retry loop handles these, but if they
            // escape (e.g. budget exhausted), surface as ApiError so
            // the gateway does not reconnect.
            TelegramError::RateLimited { retry_after_secs } => PlatformAdapterError::RateLimited {
                platform: "telegram".into(),
                retry_after_ms: retry_after_secs * 1000,
            },
            TelegramError::Transient(msg) => PlatformAdapterError::ApiError {
                code: 500,
                message: format!("transient: {}", msg),
            },
            // User errors — never trigger reconnect.
            // L4: 400 (not 404) because this is a client-side validation
            // error ("chat_id must be negative"). The deeper case "chat
            // does not exist or bot is not a member" would be 404, but
            // TDLib does not distinguish these at the error-code level.
            TelegramError::InvalidChatId(m) => PlatformAdapterError::ApiError {
                code: 400,
                message: format!("InvalidChatId: {}", m),
            },
            TelegramError::InvalidFileId(m) => PlatformAdapterError::ApiError {
                code: 400,
                message: format!("InvalidFileId: {}", m),
            },
            TelegramError::Envelope(m) => PlatformAdapterError::ApiError {
                code: 400,
                message: format!("envelope: {}", m),
            },
            TelegramError::Auth(m) => PlatformAdapterError::ApiError {
                code: 401,
                message: crate::error::redact_credentials(&m),
            },
            TelegramError::Config(m) => PlatformAdapterError::ApiError {
                code: 500,
                message: format!("config: {}", m),
            },
            TelegramError::Unimplemented(m) => PlatformAdapterError::ApiError {
                code: 501,
                message: m,
            },
            // Catch-all — IO, JSON, base64, SendFailed, TdlibClient.
            other => PlatformAdapterError::ApiError {
                code: 500,
                message: crate::error::redact_credentials(&other.to_string()),
            },
        }
    }
}

/// R6 WIRE-C2: centralised i64 chat_id → canonical domain string conversion.
/// Both the send path (`domain_id`) and the receive path (`receive_messages`)
/// must produce the same `BroadcastDomainId` for the same numeric chat_id.
/// `i64::to_string()` is locale-independent and produces `-1001234567890`.
/// The send path's `.trim().to_lowercase()` is a no-op on numeric strings, so
/// the two paths agree. Using a single helper ensures they stay in sync.
///
/// PERF-M1: `i64::to_string()` allocates a small stack-then-heap string
/// (~12 chars for a Telegram chat_id). This is called once per received
/// message, but the dominant cost downstream is the SHA-256 hash in
/// `BroadcastDomainId::new()` and the BTreeMap lookup, both of which
/// are O(1) and dwarf the string formatting. Pre-allocating a reusable
/// buffer (e.g. `itoa` crate or `format_buf!`) would save ~1 alloc per
/// message but adds complexity for negligible gain. Not optimised further.
fn chat_id_to_domain_string(chat_id: i64) -> String {
    chat_id.to_string()
}

impl<C: TelegramClient> TelegramAdapter<C> {
    /// Register a domain → chat_id mapping. This is an explicit escape hatch
    /// when the auto-population in `domain_id` is not what the caller wants.
    ///
    /// Normalises the `chat_id` (trim + lowercase) and validates it via
    /// `parse_chat_id` before storing, matching `domain_id`'s behaviour
    /// (R4 H2). Returns `Err` with a description if the chat_id is invalid
    /// (empty, non-numeric, or non-negative).
    pub fn register_domain(&self, domain: &BroadcastDomainId, chat_id: &str) -> Result<(), String> {
        let normalized = chat_id.trim().to_lowercase();
        // Validate before storing — surface registration errors early rather
        // than deep in send_envelope as an Unreachable error.
        crate::client::parse_chat_id(&normalized).map_err(|e| {
            format!(
                "invalid chat_id '{}' for domain registration: {}",
                chat_id, e
            )
        })?;
        self.domain_chat_ids
            .write()
            .insert(domain.domain_hash, normalized);
        Ok(())
    }

    /// Look up the chat_id for a domain hash.
    pub fn chat_id_for_domain(&self, domain: &BroadcastDomainId) -> Option<String> {
        self.domain_chat_ids
            .read()
            .get(&domain.domain_hash)
            .cloned()
    }
}

#[async_trait]
impl<C: TelegramClient + Send + Sync> PlatformAdapter for TelegramAdapter<C> {
    #[tracing::instrument(skip(self, envelope_obj), fields(chat_id))]
    async fn send_message(
        &self,
        domain: &BroadcastDomainId,
        envelope_obj: &DeterministicEnvelope,
        // RFC-0850: payload is now part of the trait signature.
        // Telegram adapter forwards the envelope via sendMessage/sendDocument
        // and does not separately serialise the payload bytes onto the wire;
        // payload handling is tracked as a follow-up.
        _payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        let chat_id = self.chat_id_for_domain(domain).ok_or_else(|| {
            // H2: the precondition for send_envelope is that the caller has
            // called `domain_id(chat_id)` (or `register_domain`) at some prior
            // point. Surface that loudly so it is clear what to do.
            PlatformAdapterError::Unreachable {
                platform: "telegram".into(),
                reason: "domain not registered: call register_domain() after domain_id()".into(),
            }
        })?;
        // PERF-H3: allocate wire buffer with known capacity (282 bytes typical).
        // L4: removed thread_local buffer — the previous implementation cloned
        // the buffer on every call, defeating the reuse intent. Direct
        // allocation is simpler and equally fast for this size.
        let mut wire = Vec::with_capacity(282);
        envelope_obj.write_wire_bytes(&mut wire);
        // Mission Architecture line 60-62: small envelopes via sendMessage,
        // large via sendDocument. Threshold: 4096 chars (Telegram text message
        // limit on the base64-encoded string). sendDocument receives the raw
        // wire bytes (no encoding overhead); the encoded envelope is embedded
        // in the caption for the receive path to recover.
        let encoded = envelope::encode_envelope(&wire);
        let text_path = encoded.len() <= 4096;
        tracing::debug!(
            chat_id = %chat_id,
            envelope_size = wire.len(),
            encoded_size = encoded.len(),
            send_as_document = !text_path,
            "send_envelope: routing envelope"
        );
        let sent = if text_path {
            self.with_retry(|| {
                let chat_id = chat_id.clone();
                let encoded = encoded.clone();
                let client = &self.client;
                async move { client.send_message(&chat_id, &encoded).await }
            })
            .await?
        } else {
            self.with_retry(|| {
                let chat_id = chat_id.clone();
                let encoded = encoded.clone();
                let wire = wire.clone();
                let client = &self.client;
                async move {
                    client
                        .send_envelope(&chat_id, &encoded, "envelope.bin", &wire)
                        .await
                }
            })
            .await?
        };
        tracing::info!(
            message_id = %sent.id,
            delivered_at = sent.timestamp,
            "send_envelope: delivered"
        );
        Ok(DeliveryReceipt {
            platform_message_id: sent.id,
            delivered_at: sent.timestamp as u64,
        })
    }

    #[tracing::instrument(skip(self), fields(domain_hash = ?domain.domain_hash))]
    async fn receive_messages(
        &self,
        domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
        let updates =
            self.client
                .receive_updates()
                .await
                .map_err(|e| PlatformAdapterError::Unreachable {
                    platform: "telegram".into(),
                    reason: e.to_string(),
                })?;
        let domain_hash = domain.domain_hash;
        // H5: filter out self-authored messages at the adapter boundary, not
        // at the gateway. Compare on the numeric user_id (H4) so the filter is
        // robust to formatting changes in the from string.
        //
        // M7: compare on the structured `MessageSender` enum (no string
        // parsing) — the legacy `from_legacy` string is kept in the
        // outgoing metadata for back-compat.
        let self_id = self.self_handle.user_id();
        let messages: Vec<_> = updates
            .into_iter()
            .filter_map(|u| match u {
                crate::client::TelegramUpdate::NewMessage(nm) => {
                    // Drop self-authored messages.
                    // SM-L2: only User sender is self-loop filtered; Chat sender is legitimate
                    if let (Some(my_id), crate::client::MessageSender::User(from_id)) =
                        (self_id, &nm.from)
                    {
                        if from_id == &my_id {
                            return None;
                        }
                    }
                    // R6 WIRE-C2: use the centralised helper so send and receive paths
                    // produce the same domain hash for the same numeric chat_id.
                    let chat_id_str = chat_id_to_domain_string(nm.chat_id);
                    let msg_domain = BroadcastDomainId::new(PlatformType::Telegram, &chat_id_str);
                    if msg_domain.domain_hash != domain_hash {
                        return None;
                    }
                    let mut metadata = std::collections::BTreeMap::new();
                    metadata.insert("chat_id".into(), nm.chat_id.to_string());
                    metadata.insert("from".into(), nm.from_legacy);
                    Some(RawPlatformMessage {
                        platform_id: nm.message.clone(),
                        payload: nm.message.into_bytes(),
                        metadata,
                    })
                }
                // API-M2: MessageEdited/FileDownloaded not handled by adapter (future).
                // Log at debug level so operators can see these are being dropped
                // without cluttering production logs. The gateway should not
                // depend on receiving these — they are informational only.
                crate::client::TelegramUpdate::MessageEdited(me) => {
                    tracing::debug!(
                        chat_id = me.chat_id,
                        message_id = %me.message_id,
                        "receive_messages: dropping MessageEdited (not yet handled)"
                    );
                    None
                }
                crate::client::TelegramUpdate::FileDownloaded(fd) => {
                    tracing::debug!(
                        file_id = %fd.file_id,
                        local_path = %fd.local_path,
                        size = fd.size,
                        "receive_messages: dropping FileDownloaded (not yet handled)"
                    );
                    None
                }
                // Catch-all for future TelegramUpdate variants added upstream.
                // The enum is #[non_exhaustive]; this arm ensures forward
                // compatibility without a compile error.
                #[allow(unreachable_patterns)]
                _ => {
                    tracing::debug!(
                        "receive_messages: dropping unrecognised TelegramUpdate variant"
                    );
                    None
                }
            })
            .collect();
        tracing::debug!(
            domain_hash = %format!("{:02x?}", domain_hash),
            received_count = messages.len(),
            "receive_messages: returning updates"
        );
        Ok(messages)
    }

    #[tracing::instrument(skip(self, raw))]
    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError> {
        let wire = envelope::decode_envelope(std::str::from_utf8(&raw.payload).map_err(|e| {
            PlatformAdapterError::ApiError {
                code: 400,
                message: format!("invalid utf8 in payload: {}", e),
            }
        })?)
        .map_err(|e| {
            // R4 C1: envelope decode failures (base64 errors, wrong length)
            // are API errors (400), not transport failures. The gateway
            // should not reconnect on bad payloads.
            PlatformAdapterError::ApiError {
                code: 400,
                message: e.to_string(),
            }
        })?;
        let env = DeterministicEnvelope::from_wire_bytes(&wire).map_err(|e| {
            // R4 C1: `from_wire_bytes` failing on a known-length, known-version
            // payload means the payload is structurally invalid (bad hash,
            // bad signature). This is also an API error, not transport.
            PlatformAdapterError::ApiError {
                code: 400,
                message: e.to_string(),
            }
        })?;
        // M-15: verification is unconditional. It used to run only when an
        // operator had configured `verifying_key`, so a default deployment
        // authenticated nothing at all, and when it did run it verified against
        // the operator's key rather than the envelope's own claimed peer —
        // which let any chat participant forge a frame by signing with a key
        // they control and naming someone else's peer. Both halves are closed
        // here: the envelope is always verified against `env.source_peer`, and
        // the configured key is now a pin on top of that rather than a
        // substitute for it.
        //
        // The envelope's own claimed peer is the key. There is no registry at
        // this call site to say which algorithm that key speaks — binding a
        // real per-peer algorithm is CD-6's work, so Ed25519 is named
        // explicitly and the assumption is stated rather than left implicit.
        env.verify(&octo_algo_ed25519::ed25519_algorithm_id(), &env.source_peer)
            .map_err(|e| {
                // CRYPTO-H3: collapse all verify errors to a single ApiError(401)
                // to avoid timing oracles on error messages.
                tracing::debug!(error = %e, "canonicalize: signature verification failed");
                PlatformAdapterError::ApiError {
                    code: 401,
                    message: "signature verification failed".into(),
                }
            })?;
        // The operator-configured key is a PIN, not the verification key: the
        // envelope must already have verified under its own `source_peer`, and
        // this only narrows which peers this adapter will accept at all.
        if let Some(pk) = &self.verifying_key {
            if env.source_peer != *pk {
                tracing::debug!("canonicalize: source_peer is not the pinned verifying key");
                return Err(PlatformAdapterError::ApiError {
                    code: 401,
                    message: "signature verification failed".into(),
                });
            }
        }
        Ok(env)
    }

    fn capabilities(&self) -> CapabilityReport {
        CapabilityReport {
            // Telegram's text message cap is 4096 chars for the base64-encoded
            // envelope string (R4 H1). Envelopes larger than this threshold
            // are sent via sendDocument (which accepts up to 2 GB via TDLib).
            // The `send_envelope` method handles routing automatically.
            // SM-L3: 4096 is the base64-encoded envelope text cap; larger goes via sendDocument
            max_payload_bytes: 4096,
            // Telegram's 4096 is a character count on the base64 envelope
            // string, per the comment above. UNCERTAIN between code points and
            // UTF-16 code units: Telegram documents 4096 "characters" and the
            // tree does not pin which. Settle by sending an astral-plane emoji
            // sequence and observing where the API rejects it.
            max_payload_unit: octo_network::dot::adapters::CeilingUnit::Chars,
            supports_fragmentation: true,
            // The oversize path is `sendDocument` — a platform upload, not
            // transport-side reassembly — so the narrow R-Frag-4 flag is false.
            supports_native_fragmentation: false,
            supports_encryption: false,
            supports_raw_binary: false,
            rate_limit_per_second: 30,
            media_capabilities: Some(MediaCapabilities {
                max_upload_bytes: 2_000_000_000,
                supported_mime_types: vec![
                    "application/octet-stream".into(),
                    "image/*".into(),
                    "video/*".into(),
                    "audio/*".into(),
                ],
            }),
            ..Default::default()
        }
    }

    #[tracing::instrument(skip(self))]
    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
        // Normalize before hashing so whitespace/case differences produce the
        // same domain hash (R10-C4).
        let normalized = platform_id.trim().to_lowercase();
        let domain = BroadcastDomainId::new(PlatformType::Telegram, &normalized);
        // Store the normalized form so send_envelope can route the chat_id
        // without re-parsing whitespace.
        self.domain_chat_ids
            .write()
            .insert(domain.domain_hash, normalized);
        domain
    }

    fn platform_type(&self) -> PlatformType {
        PlatformType::Telegram
    }

    fn replay_protection(&self, _envelope_id: &[u8; 32]) -> bool {
        // R7 CRYPTO-M3: Replay protection is disabled at the adapter level.
        // The DOT network's `DeterministicEnvelope` uses `envelope_id` + timestamp
        // for dedup, but the adapter does not maintain a bloom filter or window.
        // The gateway is responsible for discarding duplicate `envelope_id`s.
        // In a public chat, any previously-seen envelope can be re-posted.
        true
    }

    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        // OBS-C5: basic health check — report adapter identity state
        let has_identity = self.self_handle.user_id().is_some();
        let registered_domains = self.domain_chat_ids.read().len();
        tracing::debug!(
            has_identity,
            registered_domains,
            "health_check: adapter state"
        );
        if !has_identity {
            // Missing identity is not fatal (auth may still be pending),
            // but log it so operators see the adapter is warming up.
            tracing::info!("health_check: awaiting identity (auth pending)");
        }
        Ok(())
    }

    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        // CR-H4: cancel any in-flight with_retry sleeps
        self.cancel.cancel();
        tracing::debug!("TelegramAdapter: shutdown initiated, cancellation token fired");
        Ok(())
    }

    fn self_handle(&self) -> Option<String> {
        // Returns an opaque display string for the bot's identity.
        // Format is "telegram:user:<id>" (numeric) with user_id preferred,
        // falling back to "telegram:user:<username>" if only username is
        // known. Treat as opaque; do not parse. The user_id is the canonical
        // identifier for self-loop filtering (done in receive_messages via
        // SelfHandle::is_self).
        self.self_handle
            .user_id()
            .map(|id| format!("telegram:user:{}", id))
            .or_else(|| {
                self.self_handle
                    .username()
                    .map(|u| format!("telegram:user:{}", u))
            })
    }

    async fn upload_media(
        &self,
        filename: &str,
        data: &[u8],
        mime_type: &str,
    ) -> Result<String, PlatformAdapterError> {
        // H2: avoid silent non-determinism. If exactly one domain is registered
        // we can route deterministically. If multiple are registered, picking
        // any one would be ambiguous from the caller's perspective; require
        // the explicit `upload_media_to_domain` path instead.
        let domains: Vec<[u8; 32]> = self.domain_chat_ids.read().keys().copied().collect();
        if domains.is_empty() {
            return Err(PlatformAdapterError::Unreachable {
                platform: "telegram".into(),
                reason: "no registered domain for upload_media".into(),
            });
        }
        if domains.len() > 1 {
            return Err(PlatformAdapterError::Unreachable {
                platform: "telegram".into(),
                reason: "multiple domains registered; use upload_media_to_domain to disambiguate"
                    .into(),
            });
        }
        let domain = BroadcastDomainId {
            platform_type: PlatformType::Telegram as u16,
            domain_hash: domains[0],
        };
        self.upload_media_to_domain(&domain, filename, data, mime_type)
            .await
    }

    /// Download a file by TDLib file_id.
    ///
    /// CR-C1: Retry on `RateLimited` will re-download from byte 0.
    /// The previous partial download is orphaned in `<data_dir>/files/`.
    /// TDLib downloads are internally queued; retrying just adds another
    /// queued chunk. Consider not retrying downloads on RateLimited.
    async fn download_media(&self, file_id: &str) -> Result<Vec<u8>, PlatformAdapterError> {
        // CR-C1: non-idempotent — RateLimited not retried for downloads
        self.with_retry_non_idempotent(|| {
            let file_id = file_id.to_string();
            let client = &self.client;
            async move { client.download_file(&file_id).await }
        })
        .await
    }
}

impl<C: TelegramClient> TelegramAdapter<C> {
    /// Explicit, deterministic upload routing: callers that have multiple
    /// registered domains can target a specific one by passing the
    /// `BroadcastDomainId` they obtained from `domain_id(chat_id)` (or by
    /// constructing one directly). This is the unambiguous counterpart to
    /// the trait's default `upload_media` (which errors on multi-domain
    /// configurations; see H2).
    /// Upload a file to a specific domain.
    ///
    /// CR-C1: Retry on `RateLimited` will restart the TDLib upload from byte 0.
    /// This is not idempotent — a partial upload followed by a retry will
    /// consume 2x bandwidth and may produce duplicate server-side files.
    /// If rate-limit sensitivity is critical, callers should handle
    /// `PlatformAdapterError::RateLimited` themselves and decide whether to
    /// retry the entire upload.
    pub async fn upload_media_to_domain(
        &self,
        domain: &BroadcastDomainId,
        filename: &str,
        data: &[u8],
        _mime_type: &str,
    ) -> Result<String, PlatformAdapterError> {
        let chat_id =
            self.chat_id_for_domain(domain)
                .ok_or_else(|| PlatformAdapterError::Unreachable {
                    platform: "telegram".into(),
                    reason: "domain not registered".into(),
                })?;
        // R6 MEM-C1: clone the upload data ONCE outside the retry closure
        let data = data.to_vec();
        // CR-C1: use non-idempotent retry — RateLimited is not retried for uploads
        self.with_retry_non_idempotent(move || {
            let chat_id = chat_id.clone();
            let filename = filename.to_string();
            let data = data.clone();
            let client = &self.client;
            async move { client.send_file(&chat_id, &filename, &data).await }
        })
        .await
        .map(|s| s.id)
    }

    /// Run an async closure with exponential-backoff retry on
    /// `TelegramError::RateLimited` and `TelegramError::Transient`.
    /// Non-recoverable errors return immediately. Generic over success type
    /// `T` so both send (SentMessage) and download (Vec<u8>) paths use it.
    /// Run an async operation with retry on RateLimited and Transient errors.
    ///
    /// CR-C1: Assumes the operation is idempotent. For uploads (`send_file`,
    /// `send_envelope`), retry will restart the TDLib transfer from byte 0,
    /// wasting bandwidth and potentially creating duplicate messages.
    /// For downloads, retry orphans the prior partial file.
    pub(crate) async fn with_retry<F, Fut, T>(&self, mut op: F) -> Result<T, PlatformAdapterError>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, crate::error::TelegramError>>,
    {
        let mut attempt: u32 = 0;
        loop {
            match op().await {
                Ok(sent) => return Ok(sent),
                Err(crate::error::TelegramError::RateLimited { retry_after_secs }) => {
                    if !self.retry_config.should_retry(attempt) {
                        tracing::warn!(
                            attempt,
                            max_retries = self.retry_config.max_retries,
                            "with_retry: rate-limited budget exhausted after {} attempts",
                            attempt + 1
                        );
                        // CR-M3: return RateLimited instead of Unreachable so the
                        // gateway knows to back off rather than reconnect.
                        return Err(PlatformAdapterError::RateLimited {
                            platform: "telegram".into(),
                            retry_after_ms: default_backoff(attempt).as_millis() as u64,
                        });
                    }
                    let backoff = std::cmp::max(
                        Duration::from_secs(retry_after_secs),
                        default_backoff(attempt),
                    );
                    // CR-H4: cooperative cancellation during backoff
                    tokio::select! {
                        _ = self.cancel.cancelled() => {
                            tracing::warn!("with_retry: cancelled during rate-limit backoff");
                            return Err(PlatformAdapterError::Unreachable {
                                platform: "telegram".into(),
                                reason: "operation cancelled".into(),
                            });
                        }
                        _ = tokio::time::sleep(backoff) => {}
                    }
                    attempt = attempt.saturating_add(1);
                }
                // M6: 5xx / "connection failed" / "connection closed" errors
                // from TDLib are recoverable. Same `should_retry` policy as
                // `RateLimited`, but the floor is the *configurable* backoff
                // (no `retry_after_secs` hint from the server, and tests need
                // a way to shrink the wait without changing `default_backoff`).
                Err(crate::error::TelegramError::Transient(msg)) => {
                    if !self.retry_config.should_retry(attempt) {
                        tracing::warn!(
                            attempt,
                            error = %msg,
                            max_retries = self.retry_config.max_retries,
                            "with_retry: transient budget exhausted after {} attempts", attempt + 1
                        );
                        return Err(PlatformAdapterError::Unreachable {
                            platform: "telegram".into(),
                            reason: format!(
                                "transient error after {} attempts: {}",
                                attempt + 1,
                                msg
                            ),
                        });
                    }
                    let backoff = self.retry_config.delay_for_attempt(attempt);
                    // CR-H4: cooperative cancellation during backoff
                    tokio::select! {
                        _ = self.cancel.cancelled() => {
                            tracing::warn!("with_retry: cancelled during transient backoff");
                            return Err(PlatformAdapterError::Unreachable {
                                platform: "telegram".into(),
                                reason: "operation cancelled".into(),
                            });
                        }
                        _ = tokio::time::sleep(backoff) => {}
                    }
                    attempt = attempt.saturating_add(1);
                }
                // R5 error-prop-C1, H3: non-retryable errors propagate via
                // the `From<TelegramError> for PlatformAdapterError` impl,
                // which preserves the typed discriminant. This prevents
                // user errors (InvalidChatId, InvalidFileId, Auth, Config,
                // Envelope, Unimplemented) from being flattened into
                // `Unreachable` and triggering a gateway reconnect.
                // CR-M5: SendFailed, Auth, Config non-retryable by design
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Run an async operation with retry on Transient errors ONLY.
    /// CR-C1: RateLimited errors are returned immediately without retry.
    /// Use for non-idempotent operations (file uploads, downloads).
    pub(crate) async fn with_retry_non_idempotent<F, Fut, T>(
        &self,
        mut op: F,
    ) -> Result<T, PlatformAdapterError>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, crate::error::TelegramError>>,
    {
        let mut attempt: u32 = 0;
        loop {
            match op().await {
                Ok(sent) => return Ok(sent),
                Err(crate::error::TelegramError::RateLimited { retry_after_secs }) => {
                    return Err(PlatformAdapterError::RateLimited {
                        platform: "telegram".into(),
                        retry_after_ms: retry_after_secs * 1000,
                    });
                }
                Err(crate::error::TelegramError::Transient(msg)) => {
                    if !self.retry_config.should_retry(attempt) {
                        tracing::warn!(
                            attempt,
                            error = %msg,
                            max_retries = self.retry_config.max_retries,
                            "with_retry_non_idempotent: budget exhausted after {} attempts",
                            attempt + 1
                        );
                        return Err(PlatformAdapterError::Unreachable {
                            platform: "telegram".into(),
                            reason: format!(
                                "transient error after {} attempts: {}",
                                attempt + 1,
                                msg
                            ),
                        });
                    }
                    let backoff = self.retry_config.delay_for_attempt(attempt);
                    tokio::select! {
                        _ = self.cancel.cancelled() => {
                            tracing::warn!("with_retry_non_idempotent: cancelled");
                            return Err(PlatformAdapterError::Unreachable {
                                platform: "telegram".into(),
                                reason: "operation cancelled".into(),
                            });
                        }
                        _ = tokio::time::sleep(backoff) => {}
                    }
                    attempt = attempt.saturating_add(1);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Resolve a message by chat_id and message_id, then download its
    /// attached media. First resolves the message to a file_id via
    /// `get_file_id_for_message`, then downloads the file via
    /// `download_media`.
    #[cfg(feature = "real-tdlib")]
    pub async fn download_media_from_message(
        &self,
        chat_id: i64,
        message_id: i64,
    ) -> Result<Vec<u8>, PlatformAdapterError> {
        let file_id = self
            .with_retry(|| {
                let client = &self.client;
                async move { client.get_file_id_for_message(chat_id, message_id).await }
            })
            .await?;
        self.download_media(&file_id).await
    }
}
