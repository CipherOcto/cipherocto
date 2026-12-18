//! Platform adapter trait (RFC-0850 §8)

use async_trait::async_trait;

use crate::dot::domain::{BroadcastDomainId, PlatformType};
use crate::dot::envelope::DeterministicEnvelope;
use crate::dot::error::PlatformAdapterError;

pub mod abi;
pub mod backoff;
pub mod coordinator_admin;
pub mod registry;
#[cfg(feature = "wasm")]
pub mod wasm_runtime;

/// Result of delivering an envelope to a platform
#[derive(Clone, Debug)]
pub struct DeliveryReceipt {
    /// Platform-specific message identifier
    pub platform_message_id: String,
    /// Epoch when delivery was confirmed
    pub delivered_at: u64,
}

/// Raw message received from a platform
#[derive(Clone, Debug)]
pub struct RawPlatformMessage {
    /// Platform-specific message identifier
    pub platform_id: String,
    /// Raw payload bytes
    pub payload: Vec<u8>,
    /// Platform-specific metadata (opaque to DOT)
    pub metadata: std::collections::BTreeMap<String, String>,
}

/// The unit in which a [`CapabilityReport::max_payload_bytes`] ceiling is
/// expressed.
///
/// This exists because `max_payload_bytes` alone is ambiguous. Before this
/// enum, the same `usize` meant at least five different things across the
/// adapters — sometimes a byte ceiling, sometimes a character count — while
/// `PlatformAdapterError::PayloadTooLarge` reports the number as a byte
/// ceiling regardless. A caller that compares a byte length against a
/// character ceiling is wrong in **both** directions: it rejects payloads the
/// platform would accept, and it accepts payloads the platform will refuse
/// (a multi-byte character makes one "character" cost up to four bytes, so
/// the two numbers diverge by a factor of up to four).
///
/// "Characters" is itself not one thing. The word has three meanings in the
/// wild, and the platforms that use it disagree:
///
/// - [`CeilingUnit::Chars`] — Unicode scalar values / code points.
/// - [`CeilingUnit::Utf16Units`] — UTF-16 code units, which is what Telegram
///   enforces: an emoji outside the BMP costs two.
/// - [`CeilingUnit::Graphemes`] — grapheme clusters, which is what Bluesky
///   enforces: a combining sequence or a ZWJ emoji sequence costs one.
///
/// The unit must be *declared*, not inferred: [`CeilingUnit::Bytes`] is the
/// `Default` only so that `..Default::default()` call sites keep compiling,
/// and the security-regression gate in `octo-cli` requires every adapter's
/// `capabilities()` to set the field explicitly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CeilingUnit {
    /// The ceiling counts bytes of the encoded payload.
    #[default]
    Bytes,
    /// The ceiling counts Unicode scalar values (code points).
    Chars,
    /// The ceiling counts UTF-16 code units (Telegram's rule).
    Utf16Units,
    /// The ceiling counts grapheme clusters (Bluesky's rule).
    Graphemes,
}

/// Platform capabilities report
#[derive(Clone, Debug, Default)]
pub struct CapabilityReport {
    /// Maximum payload size for this platform, expressed in
    /// [`Self::max_payload_unit`].
    ///
    /// The field name says "bytes" for historical reasons, but the number is
    /// **not** always a byte count — the unit is declared in
    /// [`Self::max_payload_unit`], and that declaration is authoritative.
    /// Read the two together; neither is meaningful alone.
    pub max_payload_bytes: usize,
    /// The unit of [`Self::max_payload_bytes`]. Set explicitly by every
    /// adapter — see [`CeilingUnit`] for why the number alone is not
    /// interpretable.
    pub max_payload_unit: CeilingUnit,
    /// Whether this adapter can deliver a payload larger than
    /// [`Self::max_payload_bytes`], **by any mechanism** — native upload, a
    /// platform-side attachment, §9 `EnvelopeFragment` frames the adapter
    /// encodes itself, or a transport that reassembles for it.
    ///
    /// This is the *broad* flag. It is deliberately **not** the same thing as
    /// [`Self::supports_native_fragmentation`], which is narrow: see that
    /// field's documentation. Conflating the two sends a reader looking for an
    /// encode path that correctly does not exist.
    pub supports_fragmentation: bool,
    /// Whether **the transport itself** splits an oversized payload and
    /// reassembles it transparently, so the adapter needs no §9 encode path
    /// and no reassembly buffer (RFC-0850 §R-Frag-4).
    ///
    /// The three mechanisms RFC-0850 §R-Frag-3 distinguishes are: the adapter
    /// encoding and reassembling §9 frames itself; native media upload through
    /// a platform reference; and this one — the transport doing the splitting
    /// and the reassembling. Only the third sets this field.
    ///
    /// This is **not** the same as [`Self::supports_fragmentation`], whose
    /// broad meaning is "this adapter can deliver a payload larger than
    /// `max_payload_bytes`, by any mechanism". An adapter that encodes §9
    /// frames itself sets the broad flag and leaves this one `false` — that is
    /// the opposite mechanism, because the adapter owns both halves.
    ///
    /// `true` means §9 is unnecessary for that carrier, not that §9 is
    /// optional wherever it is needed. Every adapter must set this explicitly
    /// inside `capabilities()`; the security-regression gate in `octo-cli`
    /// enforces that, and fails any adapter that claims `true` without a
    /// reassembly path.
    pub supports_native_fragmentation: bool,
    /// Whether the platform supports encryption
    pub supports_encryption: bool,
    /// Whether the platform carries raw binary payloads (native byte transport).
    /// Text-based platforms (chat apps) set this to `false` — they require
    /// DOT/1/{b64} or DOT/2/{msg_id} encoding. Native transports (P2P, WebRTC)
    /// set this to `true` — they send raw `to_wire_bytes()` directly.
    pub supports_raw_binary: bool,
    /// Rate limit (messages per second)
    pub rate_limit_per_second: u32,
    /// Media upload capabilities (None if not supported)
    pub media_capabilities: Option<MediaCapabilities>,
    /// Whether the platform supports receiving fragmented (DOT/2)
    /// messages. When `true`, the gateway may receive
    /// `RawPlatformMessage` entries whose `payload` is a DOT/1
    /// caption and whose `metadata["document_id"]` carries a
    /// platform-specific file reference that `download_media`
    /// can resolve.
    pub supports_receive_fragments: bool,
    /// Whether the platform surfaces message edits. When `true`,
    /// `receive_messages` may yield messages whose
    /// `metadata["edited"] == "true"` and whose `platform_id`
    /// contains an edit marker (e.g. `"{msg_id}:edited"`).
    pub supports_edited_messages: bool,
    /// Maximum fragment size in bytes. When fragmentation is
    /// supported (`supports_fragmentation == true`), this is
    /// the largest payload the adapter will upload as a single
    /// fragment. Distinct from `max_payload_bytes` (the inline
    /// text limit). `None` means "no explicit fragment cap"
    /// (the adapter uses its own internal limit).
    pub max_fragment_size: Option<usize>,
}

/// Media upload capabilities for platforms that support native file upload.
#[derive(Clone, Debug, Default)]
pub struct MediaCapabilities {
    /// Maximum upload size in bytes
    pub max_upload_bytes: usize,
    /// Supported MIME types (empty = all)
    pub supported_mime_types: Vec<String>,
}

/// Trait for platform-specific transport adapters (RFC-0850 S8.2)
///
/// Each adapter bridges one or more broadcast domains into the DOT overlay.
///
/// **RFC method name mapping:** The implementation uses shorter names than the RFC:
/// - `capabilities()` -> RFC `validate_capabilities` (S8.2)
/// - `domain_id()` -> RFC `deterministic_domain_id` (S8.2)
/// - `platform_type()` -> RFC `replay_protection.platform_type` (S8.2)
/// - `replay_protection()` -> RFC `replay_protection.check` (S8.2, S11.2)
#[async_trait]
pub trait PlatformAdapter: Send + Sync {
    /// Send a complete DOT message (envelope + payload) to the platform (RFC-0850 S8.2).
    ///
    /// The `envelope` carries routing metadata. The `payload` carries the actual data.
    /// Adapters encode both for platform-specific transport (see RFC-0850 §8.6).
    async fn send_message(
        &self,
        domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError>;

    /// Send a complete DOT message to **one** named peer, and to no other
    /// peer (RFC-0876 Rule G5.19, RFC-0982 Rule D7c).
    ///
    /// `peer` is the 32-byte node id of the peer the envelope names. An
    /// adapter whose carrier can reach one peer at a time (a TCP connection
    /// to that peer's endpoint) overrides this and confines delivery to that
    /// single peer. The default refuses with `Unimplemented`: an adapter that
    /// cannot address one peer MUST NOT fall back to the fan-out, because
    /// the fan-out delivers to peers the rule does not name.
    async fn send_message_to_peer(
        &self,
        _peer: [u8; 32],
        _domain: &BroadcastDomainId,
        _envelope: &DeterministicEnvelope,
        _payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        Err(PlatformAdapterError::Unimplemented {
            platform: "unknown".into(),
            action: "a single named peer is not addressable by this adapter".into(),
        })
    }

    /// Receive raw messages from the platform (RFC-0850 S8.2: `receive_envelope`).
    async fn receive_messages(
        &self,
        domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError>;

    /// Convert platform-specific message to canonical envelope (RFC-0850 S8.2).
    fn canonicalize(
        &self,
        raw: &RawPlatformMessage,
    ) -> Result<DeterministicEnvelope, PlatformAdapterError>;

    /// Report platform capabilities (RFC-0850 S8.2: `validate_capabilities`).
    fn capabilities(&self) -> CapabilityReport;

    /// Compute deterministic domain ID from platform-specific identifier (RFC-0850 S8.2: `deterministic_domain_id`).
    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId;

    /// The platform type this adapter handles (RFC-0850 S8.2: `replay_protection.platform_type`).
    fn platform_type(&self) -> PlatformType;

    /// Check replay protection for an envelope (RFC-0850 S8.2, S11.2).
    /// Returns true if the envelope has NOT been seen before (is fresh).
    fn replay_protection(&self, _envelope_id: &[u8; 32]) -> bool {
        // Default: no replay protection at adapter level (handled by gateway)
        true
    }

    /// Health check — periodic liveness probe (RFC-0850 S8.4).
    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        Ok(())
    }

    /// Graceful shutdown — flush pending messages (RFC-0850 S8.4).
    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        Ok(())
    }

    /// Return the bot's own handle/identity on this platform.
    ///
    /// Used by the gateway to drop self-authored messages and prevent
    /// relay loops (ZeroClaw pattern: `self_handle()` + `drop_self_messages()`).
    ///
    /// Returns `None` by default (no self-loop protection).
    /// Adapters that handle inbound traffic MUST override this.
    fn self_handle(&self) -> Option<String> {
        None
    }

    /// Upload media to the platform (RFC-0850 S8.6, dual-mode transport).
    ///
    /// Returns a platform-specific message ID that can be used to download
    /// the media later via `download_media()`. This enables the `DOT/2/{msg_id}`
    /// wire format for efficient large payload transport.
    ///
    /// Default: not supported (returns error).
    /// Platforms with `media_capabilities` in their `CapabilityReport` MUST override this.
    async fn upload_media(
        &self,
        _filename: &str,
        _data: &[u8],
        _mime_type: &str,
    ) -> Result<String, PlatformAdapterError> {
        Err(PlatformAdapterError::Unreachable {
            platform: "unknown".into(),
            reason: "media upload not supported by this adapter".into(),
        })
    }

    /// Download media from the platform using a message ID (RFC-0850 S8.6).
    ///
    /// Returns the raw bytes of the uploaded media. Used by receivers to
    /// retrieve envelopes sent via `DOT/2/{msg_id}` wire format.
    ///
    /// Default: not supported (returns error).
    /// Platforms with `media_capabilities` in their `CapabilityReport` MUST override this.
    async fn download_media(&self, _message_id: &str) -> Result<Vec<u8>, PlatformAdapterError> {
        Err(PlatformAdapterError::Unreachable {
            platform: "unknown".into(),
            reason: "media download not supported by this adapter".into(),
        })
    }

    /// Coordinator / admin capability probe (RFC-0850 S8 extension).
    ///
    /// If this adapter implements [`CoordinatorAdmin`](adapters::coordinator_admin::CoordinatorAdmin),
    /// return a trait object pointing to the same instance. Default: `None`,
    /// meaning the adapter does not opt in to admin actions.
    ///
    /// Adapters that implement `CoordinatorAdmin` override this to:
    /// ```ignore
    /// fn as_coordinator_admin(&&self) -> Option<&&dyn CoordinatorAdmin> {
    ///     Some(self)
    /// }
    /// ```
    fn as_coordinator_admin(&self) -> Option<&dyn coordinator_admin::CoordinatorAdmin> {
        None
    }
}
