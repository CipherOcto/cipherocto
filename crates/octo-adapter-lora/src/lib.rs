//! LoRa long-range radio adapter for DOT (RFC-0850 §8.1, PlatformType::LoRa)
//!
//! LoRa radio adapter using serial port bridge. Envelopes are base64-encoded
//! and written to the serial port; incoming data is read and decoded.
//!
//! ## Configuration
//!
//! ```json
//! {
//!   "serial_port": "/dev/ttyUSB0",
//!   "baud_rate": 9600,
//!   "device_id": "lora-node-001"
//! }
//! ```
//!
//! ## Wire Format
//!
//! - **Send:** `DOT/F/<base64>\n` per fragment (base64 URL-safe, no padding,
//!   newline-delimited). A DOT envelope is a fixed 282 bytes, above LoRa's
//!   242-byte best-case ceiling, so every envelope is fragmented.
//! - **Receive:** serial lines are passed through **undecoded**;
//!   `receive_messages` reassembles fragment sets and then decodes the
//!   resulting `DOT/1/` frame to envelope wire bytes.
//! - **Max payload:** 242 bytes (LoRa best-case application payload)
//! - **Rate limit:** 1 message/second (LoRa duty cycle)

use async_trait::async_trait;
use base64::Engine;
use std::collections::BTreeMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, Mutex};

use octo_network::dot::adapters::{
    backoff::RetryConfig, CapabilityReport, DeliveryReceipt, PlatformAdapter, RawPlatformMessage,
};
use octo_network::dot::domain::{BroadcastDomainId, PlatformType};
use octo_network::dot::envelope::DeterministicEnvelope;
use octo_network::dot::error::PlatformAdapterError;
use octo_network::dot::fragment_frame;
use octo_time::wall::WallClock;

// ── Configuration ──────────────────────────────────────────────────

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LoraConfig {
    /// Serial port path (e.g., "/dev/ttyUSB0").
    pub serial_port: String,
    /// Baud rate for serial communication. Default: 9600.
    #[serde(default = "default_baud_rate")]
    pub baud_rate: u32,
    /// Device identifier for domain hashing.
    pub device_id: String,
}

fn default_baud_rate() -> u32 {
    9600
}

// ── Constants ──────────────────────────────────────────────────────

/// The largest LoRa application payload this adapter frames for.
///
/// **242, not 256.** A LoRa frame's length field is 8 bits, so the physical
/// layer tops out at 255 bytes, and the application payload is smaller again
/// because the MAC adds 8 bytes: 242 is the best case, at the fastest data
/// rates. The previous value of 256 exceeded even the physical layer's maximum,
/// so it could only ever have produced frames the radio cannot send.
///
/// **No constant is safe at every data rate.** The application payload ranges
/// from 242 bytes at the fastest rates down to 51 bytes in EU868 at SF10-SF12
/// and 11 bytes at US915 DR0. This constant is therefore an upper bound, not a
/// guarantee: an adapter deployed at a slow data rate still frames messages its
/// radio cannot carry, and reading the modem's configured data rate is the fix.
/// That is tracked as a mission rather than papered over here.
const MAX_PAYLOAD_BYTES: usize = 242;

/// DOT/1/ prefix for envelope detection.
const DOT_PREFIX: &str = "DOT/1/";

/// Longest serial line retained before the buffer is dropped.
///
/// A LoRa frame is at most `MAX_PAYLOAD_BYTES` plus a terminator, so a line
/// far longer than this is a peer that never terminates one. Without a bound,
/// `line_buf` grows until a `\n` arrives — and when that arrives is the
/// peer's decision, not this adapter's.
const MAX_LINE_BYTES: usize = 4096;

// ── Adapter ────────────────────────────────────────────────────────

pub struct LoraAdapter {
    config: LoraConfig,
    /// Receiver for incoming serial messages containing DOT envelopes.
    rx: Mutex<mpsc::Receiver<RawPlatformMessage>>,
    /// Sender — given to the serial listener task.
    tx: mpsc::Sender<RawPlatformMessage>,
    /// Whether the serial listener has been started.
    listener_started: Mutex<bool>,
    /// Partial fragment sets awaiting their remaining frames.
    ///
    /// Bounded and keyed by set id: the id is attacker-controlled, so an
    /// unbounded map keyed by it would be a memory-exhaustion vector.
    reassembly: Mutex<fragment_frame::FrameReassemblyStore>,
}

impl LoraAdapter {
    pub fn new(config: LoraConfig) -> Self {
        let (tx, rx) = mpsc::channel(4096);
        Self {
            config,
            rx: Mutex::new(rx),
            tx,
            listener_started: Mutex::new(false),
            reassembly: Mutex::new(fragment_frame::FrameReassemblyStore::new()),
        }
    }

    pub fn from_config_bytes(config: &[u8]) -> Result<Self, String> {
        let config: LoraConfig =
            serde_json::from_slice(config).map_err(|e| format!("Invalid config: {}", e))?;
        Ok(Self::new(config))
    }

    /// Start serial listener task (idempotent).
    async fn ensure_listener_started(&self) -> Result<(), PlatformAdapterError> {
        let mut started = self.listener_started.lock().await;
        if *started {
            return Ok(());
        }

        let serial_port = self.config.serial_port.clone();
        let baud_rate = self.config.baud_rate;
        let tx = self.tx.clone();

        tokio::spawn(async move {
            serial_listener(serial_port, baud_rate, tx).await;
        });

        *started = true;
        Ok(())
    }

    /// Encode envelope bytes as DOT/1/ base64.
    pub fn encode_envelope(bytes: &[u8]) -> String {
        format!(
            "DOT/1/{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
        )
    }

    /// Decode a DOT/1/ message.
    pub fn decode_message(text: &str) -> Result<Vec<u8>, String> {
        let text = text.trim();
        let b64 = text
            .strip_prefix(DOT_PREFIX)
            .ok_or("Missing DOT/1/ prefix")?;
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(b64)
            .map_err(|e| format!("Base64 decode error: {e}"))
    }

    /// Domain hash: `BLAKE3-256("lora:{device_id}")`
    pub fn domain_hash(device_id: &str) -> [u8; 32] {
        *blake3::hash(format!("lora:{}", device_id.trim().to_lowercase()).as_bytes()).as_bytes()
    }

    pub const PLATFORM_TYPE: u16 = 0x000C;
    pub fn max_payload_bytes() -> usize {
        MAX_PAYLOAD_BYTES
    }
    pub fn rate_limit_per_second() -> u32 {
        1
    }
}

// ── Serial Listener ────────────────────────────────────────────────

/// Whether a trimmed serial line is a DOT frame this adapter accepts.
///
/// Extracted from the listener so the gate is testable without a serial
/// device. Accepting only `DOT/1/` is what made LoRa drop every `DOT/F/`
/// frame its own send path produces.
fn accepts_line(trimmed: &str) -> bool {
    trimmed.starts_with(DOT_PREFIX) || trimmed.starts_with(fragment_frame::FRAGMENT_FRAME_PREFIX)
}

/// Long-running serial listener task.
/// Reads from the serial port line-by-line and forwards DOT-prefixed
/// messages to the adapter channel.
async fn serial_listener(
    serial_port: String,
    _baud_rate: u32,
    tx: mpsc::Sender<RawPlatformMessage>,
) {
    let retry = RetryConfig::default();
    let mut attempt = 0u32;

    loop {
        match tokio::fs::File::open(&serial_port).await {
            Ok(mut file) => {
                attempt = 0;
                let mut buf = vec![0u8; 4096];
                let mut line_buf = Vec::new();

                loop {
                    match file.read(&mut buf).await {
                        Ok(0) => {
                            // EOF — wait and retry
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        }
                        Ok(n) => {
                            line_buf.extend_from_slice(&buf[..n]);

                            // Process complete lines
                            while let Some(pos) = line_buf.iter().position(|&b| b == b'\n') {
                                let line_bytes = line_buf[..pos].to_vec();
                                line_buf.drain(..=pos);

                                if let Ok(line) = std::str::from_utf8(&line_bytes) {
                                    let trimmed = line.trim();
                                    // Both forms are accepted and passed
                                    // through UNDECODED. A `DOT/F/` line is one
                                    // fragment, not an envelope: decoding it
                                    // here is exactly what made fragments
                                    // unreassemblable in octo-adapter-irc
                                    // before 5f214d42d. Reassembly and
                                    // `DOT/1/` decoding happen in
                                    // `receive_messages`.
                                    if accepts_line(trimmed) {
                                        let mut metadata = BTreeMap::new();
                                        metadata.insert("serial_port".into(), serial_port.clone());
                                        let _ = tx.try_send(RawPlatformMessage {
                                            platform_id: format!("lora-{}", epoch_millis()),
                                            payload: trimmed.as_bytes().to_vec(),
                                            metadata,
                                        });
                                    }
                                }
                            }

                            // Complete lines have been consumed. A buffer
                            // still over the bound is a peer that has not
                            // terminated a line, so the partial line is
                            // dropped rather than grown without limit.
                            if line_buf.len() > MAX_LINE_BYTES {
                                eprintln!(
                                    "LoRa line exceeded {MAX_LINE_BYTES} bytes without a \
                                     terminator; dropping the partial line"
                                );
                                line_buf.clear();
                            }
                        }
                        Err(e) => {
                            eprintln!("Serial read error: {e}");
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("Serial port open error ({serial_port}): {e}");
            }
        }

        let delay = retry.delay_for_attempt(attempt.min(retry.max_retries));
        tokio::time::sleep(delay).await;
        attempt += 1;
    }
}

// ── PlatformAdapter ────────────────────────────────────────────────

fn transport_err(msg: impl Into<String>) -> PlatformAdapterError {
    PlatformAdapterError::Unreachable {
        platform: "lora".into(),
        reason: msg.into(),
    }
}

#[async_trait]
impl PlatformAdapter for LoraAdapter {
    async fn send_message(
        &self,
        _domain: &BroadcastDomainId,
        envelope: &DeterministicEnvelope,
        _payload: &[u8],
    ) -> Result<DeliveryReceipt, PlatformAdapterError> {
        let wire_bytes = envelope.to_wire_bytes();

        // A DOT envelope is a fixed 282 bytes, above LoRa's 242-byte frame
        // ceiling. RFC-0850 §8.5 lists LoRa as "Mandatory fragmentation,
        // duty-cycle aware", so the envelope is split into §9 fragments and
        // each is written as its own line.
        let frames = fragment_frame::frame_envelope(
            &wire_bytes,
            envelope.envelope_id,
            Self::max_payload_bytes(),
        )
        .map_err(|e| transport_err(format!("cannot frame envelope for LoRa: {e:?}")))?;

        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .open(&self.config.serial_port)
            .await
            .map_err(|e| {
                transport_err(format!(
                    "Cannot open serial port {}: {e}",
                    self.config.serial_port
                ))
            })?;

        for frame in &frames {
            let line = format!("{frame}\n");
            file.write_all(line.as_bytes())
                .await
                .map_err(|e| transport_err(format!("Serial write error: {e}")))?;
        }
        file.flush()
            .await
            .map_err(|e| transport_err(format!("Serial flush error: {e}")))?;

        Ok(DeliveryReceipt {
            platform_message_id: format!("lora-{}", epoch_millis()),
            delivered_at: epoch_millis(),
        })
    }

    async fn receive_messages(
        &self,
        _domain: &BroadcastDomainId,
    ) -> Result<Vec<RawPlatformMessage>, PlatformAdapterError> {
        self.ensure_listener_started().await?;
        let mut rx = self.rx.lock().await;
        let mut raw = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            raw.push(msg);
        }
        drop(rx);

        // Collapse fragment sets into one `DOT/1/` message. Anything that is
        // not a fragment — an already-complete `DOT/1/` line — passes through.
        let mut store = self.reassembly.lock().await;
        let reassembled = fragment_frame::reassemble_batch(&raw, &mut store, epoch_secs());
        drop(store);

        // `canonicalize` expects raw envelope wire bytes, so the `DOT/1/` text
        // `reassemble_batch` emits is decoded here.
        let mut out = Vec::with_capacity(reassembled.len());
        for mut message in reassembled {
            let decoded = match std::str::from_utf8(&message.payload) {
                Ok(text) if text.trim().starts_with(DOT_PREFIX) => {
                    Self::decode_message(text.trim()).ok()
                }
                _ => None,
            };
            // A line that is not `DOT/1/` text is either an incomplete
            // fragment (already consumed by `reassemble_batch`) or serial
            // noise the listener's prefix gate let through. Neither is handed
            // to `canonicalize`, which would fail with a less specific error.
            if let Some(bytes) = decoded {
                message.payload = bytes;
                out.push(message);
            }
        }
        Ok(out)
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
            DeterministicEnvelope::from_wire_bytes(&raw.payload).map_err(|e| {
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
            // Bytes: a LoRa application payload is counted in bytes, and the
            // ceiling varies with data rate rather than with encoding.
            max_payload_unit: octo_network::dot::adapters::CeilingUnit::Bytes,
            // True since `send_message` splits the 282-byte envelope into §9
            // fragments through `dot::fragment_frame`. The justification is
            // LoRa's frame budget in §8.5's current table — not the "Mandatory
            // fragmentation, duty-cycle aware" strategy column, which RFC-0850
            // v2.0.0 withdrew. This used to be `false` while the adapter
            // rejected every envelope, and `split_for_lora` — a headerless
            // chunker that could not be reassembled or verified — sat unused
            // behind that gate.
            supports_fragmentation: true,
            // The transport does not reassemble for us: LoRa delivers separate
            // application payloads, and this adapter's own §9 reassembly store
            // is what puts a fragment set back together. That is the opposite
            // mechanism, so the narrow flag stays false.
            supports_native_fragmentation: false,
            supports_encryption: false, // DOT has its own encryption
            supports_raw_binary: false,
            rate_limit_per_second: Self::rate_limit_per_second(),
            media_capabilities: None,

            ..Default::default()
        }
    }

    fn domain_id(&self, platform_id: &str) -> BroadcastDomainId {
        BroadcastDomainId::new(PlatformType::LoRa, platform_id)
    }

    fn platform_type(&self) -> PlatformType {
        PlatformType::LoRa
    }

    async fn shutdown(&self) -> Result<(), PlatformAdapterError> {
        Ok(())
    }
    async fn health_check(&self) -> Result<(), PlatformAdapterError> {
        // Check if serial port exists
        match tokio::fs::metadata(&self.config.serial_port).await {
            Ok(_) => Ok(()),
            Err(e) => Err(transport_err(format!(
                "Serial port {} not available: {e}",
                self.config.serial_port
            ))),
        }
    }
}

// ── Plugin ABI ─────────────────────────────────────────────────────

#[no_mangle]
pub extern "C" fn adapter_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn platform_type() -> u16 {
    0x000C
}

#[no_mangle]
/// # Safety
/// `config` must point to a valid buffer of at least `len` bytes.
pub unsafe extern "C" fn create_adapter(config: *const u8, config_len: usize) -> *mut () {
    if config.is_null() || config_len == 0 {
        return std::ptr::null_mut();
    }
    let bytes = std::slice::from_raw_parts(config, config_len);
    match LoraAdapter::from_config_bytes(bytes) {
        Ok(a) => Box::into_raw(Box::new(a)) as *mut (),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
/// # Safety
/// `ptr` must be a pointer previously returned by `create_adapter`.
pub unsafe extern "C" fn destroy_adapter(adapter: *mut ()) {
    if !adapter.is_null() {
        let _ = Box::from_raw(adapter as *mut LoraAdapter);
    }
}

// ── Helpers ────────────────────────────────────────────────────────

fn epoch_millis() -> u64 {
    // Wall-clock read delegated to the canonical clock.
    octo_time::wall::SystemClock.unix_millis()
}

/// Epoch seconds, the unit `FrameReassemblyStore` times partial sets in.
fn epoch_secs() -> u64 {
    epoch_millis() / 1000
}

// ── Tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_domain_hash_deterministic() {
        let h1 = LoraAdapter::domain_hash("lora-node-001");
        let h2 = LoraAdapter::domain_hash("lora-node-001");
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_domain_hash_normalized() {
        assert_eq!(
            LoraAdapter::domain_hash("LORA-NODE-001"),
            LoraAdapter::domain_hash("  lora-node-001  ")
        );
    }

    #[test]
    fn test_domain_hash_different_devices() {
        let h1 = LoraAdapter::domain_hash("node-alpha");
        let h2 = LoraAdapter::domain_hash("node-beta");
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_encode_decode_envelope() {
        let data = b"test envelope data for LoRa";
        let encoded = LoraAdapter::encode_envelope(data);
        assert!(encoded.starts_with("DOT/1/"));
        let decoded = LoraAdapter::decode_message(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_decode_invalid_prefix() {
        assert!(LoraAdapter::decode_message("NOTDOT/1/abc").is_err());
    }

    #[test]
    fn test_decode_invalid_base64() {
        assert!(LoraAdapter::decode_message("DOT/1/!!!invalid!!!").is_err());
    }

    #[test]
    fn test_platform_type() {
        assert_eq!(LoraAdapter::PLATFORM_TYPE, 0x000C);
    }

    #[test]
    fn test_abi_exports() {
        assert_eq!(adapter_version(), 1);
        assert_eq!(platform_type(), 0x000C);
    }

    #[test]
    fn test_config_from_json() {
        let json = serde_json::json!({
            "serial_port": "/dev/ttyUSB0",
            "baud_rate": 115200,
            "device_id": "lora-node-001"
        });
        let adapter =
            LoraAdapter::from_config_bytes(serde_json::to_vec(&json).unwrap().as_slice()).unwrap();
        assert_eq!(adapter.config.serial_port, "/dev/ttyUSB0");
        assert_eq!(adapter.config.baud_rate, 115200);
        assert_eq!(adapter.config.device_id, "lora-node-001");
    }

    #[test]
    fn test_config_default_baud_rate() {
        let json = serde_json::json!({
            "serial_port": "/dev/ttyUSB0",
            "device_id": "lora-node-001"
        });
        let adapter =
            LoraAdapter::from_config_bytes(serde_json::to_vec(&json).unwrap().as_slice()).unwrap();
        assert_eq!(adapter.config.baud_rate, 9600);
    }

    #[test]
    fn test_capabilities() {
        let adapter = LoraAdapter::new(LoraConfig {
            serial_port: "/dev/ttyUSB0".into(),
            baud_rate: 9600,
            device_id: "test-lora".into(),
        });
        let caps = adapter.capabilities();
        assert_eq!(caps.max_payload_bytes, MAX_PAYLOAD_BYTES);
        assert!(caps.supports_fragmentation);
        assert_eq!(caps.rate_limit_per_second, 1);
    }

    /// LoRa's frame ceiling is still below the fixed envelope wire length —
    /// which is why fragmentation is mandatory here, as RFC-0850 §8.5 says,
    /// rather than optional.
    #[test]
    fn the_ceiling_is_below_the_fixed_envelope_wire_length() {
        let wire_len = DeterministicEnvelope::default().to_wire_bytes().len();
        assert_eq!(wire_len, 282, "the DOT envelope wire length is fixed");
        assert!(
            MAX_PAYLOAD_BYTES < wire_len,
            "LoRa declares {MAX_PAYLOAD_BYTES} but every envelope is {wire_len} bytes, \
             so no envelope fits one frame"
        );
    }

    /// The frames LoRa's send path builds must each fit its ceiling and must
    /// reassemble to the envelope. The serial write itself needs a device, so
    /// this exercises the framing the send path uses rather than the write.
    #[test]
    fn frames_fit_the_ceiling_and_reassemble() {
        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();

        let frames =
            fragment_frame::frame_envelope(&wire, env.envelope_id, MAX_PAYLOAD_BYTES).unwrap();
        assert!(
            frames.len() >= 2,
            "a 282-byte envelope needs several frames"
        );

        let mut reassembler = fragment_frame::FrameReassembler::new(&frames[0], 0).unwrap();
        for frame in &frames[1..] {
            assert!(
                frame.len() <= MAX_PAYLOAD_BYTES,
                "frame is {} bytes, over the {MAX_PAYLOAD_BYTES}-byte ceiling",
                frame.len()
            );
            reassembler.add_frame(frame).unwrap();
        }
        assert_eq!(reassembler.finalize().unwrap(), wire);
    }

    #[test]
    fn test_encode_decode_roundtrip() {
        let data = vec![0u8; 200];
        for i in 0..200 {
            let mut d = data.clone();
            d[i] = 0xFF;
            let encoded = LoraAdapter::encode_envelope(&d);
            let decoded = LoraAdapter::decode_message(&encoded).unwrap();
            assert_eq!(decoded, d);
        }
    }

    // ── Receive path ───────────────────────────────────────────────
    //
    // The defect these close: the listener accepted only `DOT/1/` lines, so
    // every `DOT/F/` frame the send path produces was dropped on receive. The
    // listener needs a serial device, so these drive `receive_messages` with
    // exactly what the listener now pushes — raw line text, undecoded.

    /// The listener's gate itself, which is where the defect was. Without
    /// this test the receive-path tests below would still pass if the gate
    /// were reverted, because they push into the channel directly.
    #[test]
    fn the_listener_accepts_both_frame_forms() {
        assert!(accepts_line("DOT/1/AAAA"), "a whole message in one frame");
        assert!(
            accepts_line("DOT/F/AAAA"),
            "a fragment — the form the send path emits"
        );
        assert!(
            !accepts_line("just an ordinary serial line"),
            "noise must not reach reassembly"
        );
        assert!(!accepts_line("DOT/2/msg-1"), "native upload is not a frame");
    }

    fn test_adapter() -> LoraAdapter {
        LoraAdapter::new(LoraConfig {
            // A path that cannot be opened, so the spawned listener backs off
            // instead of competing with the test for a device.
            serial_port: "/nonexistent-lora-test-port".into(),
            baud_rate: 9600,
            device_id: "test-lora".into(),
        })
    }

    async fn push_line(adapter: &LoraAdapter, line: &str) {
        adapter
            .tx
            .send(RawPlatformMessage {
                platform_id: "lora-test".into(),
                payload: line.as_bytes().to_vec(),
                metadata: Default::default(),
            })
            .await
            .expect("test channel has room");
    }

    #[tokio::test]
    async fn frames_from_the_send_path_reassemble_on_the_receive_path() {
        let adapter = test_adapter();
        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();

        let frames =
            fragment_frame::frame_envelope(&wire, env.envelope_id, MAX_PAYLOAD_BYTES).unwrap();
        assert!(
            frames.len() >= 2,
            "a 282-byte envelope needs several frames"
        );

        for frame in &frames {
            push_line(&adapter, frame).await;
        }

        let received = adapter
            .receive_messages(&adapter.domain_id("test"))
            .await
            .unwrap();

        assert_eq!(received.len(), 1, "fragments collapse into one message");
        assert_eq!(
            received[0].payload, wire,
            "canonicalize expects raw envelope wire bytes"
        );
    }

    #[tokio::test]
    async fn an_incomplete_fragment_set_is_not_emitted() {
        let adapter = test_adapter();
        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();
        let frames =
            fragment_frame::frame_envelope(&wire, env.envelope_id, MAX_PAYLOAD_BYTES).unwrap();

        // Only the first frame arrives.
        push_line(&adapter, &frames[0]).await;

        let received = adapter
            .receive_messages(&adapter.domain_id("test"))
            .await
            .unwrap();
        assert!(
            received.is_empty(),
            "a partial set must not reach canonicalize"
        );
    }

    #[tokio::test]
    async fn a_whole_dot1_line_still_decodes() {
        // The pre-existing single-frame path must not regress when fragments
        // are added beside it.
        let adapter = test_adapter();
        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();

        push_line(&adapter, &LoraAdapter::encode_envelope(&wire)).await;

        let received = adapter
            .receive_messages(&adapter.domain_id("test"))
            .await
            .unwrap();
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].payload, wire);
    }

    #[tokio::test]
    async fn two_envelopes_do_not_mix() {
        // The store is keyed by set id, so interleaved frames from two
        // envelopes must not corrupt each other.
        let adapter = test_adapter();
        let wire = DeterministicEnvelope::default().to_wire_bytes();
        let a = fragment_frame::frame_envelope(&wire, [1u8; 32], MAX_PAYLOAD_BYTES).unwrap();
        let b = fragment_frame::frame_envelope(&wire, [2u8; 32], MAX_PAYLOAD_BYTES).unwrap();

        for i in 0..a.len() {
            push_line(&adapter, &a[i]).await;
            push_line(&adapter, &b[i]).await;
        }

        let received = adapter
            .receive_messages(&adapter.domain_id("test"))
            .await
            .unwrap();
        assert_eq!(received.len(), 2, "both sets completed independently");
        for message in &received {
            assert_eq!(message.payload, wire);
        }
    }

    /// The send path's serial write, which no test covered.
    ///
    /// `send_message` frames the envelope and writes each frame as its own
    /// line to the configured serial port. Every other test in this module
    /// feeds `receive_messages` through the channel helper, so the framing was
    /// covered and the **write** was not — an adapter whose send path has no
    /// test cannot be said to work.
    ///
    /// The port is opened with `write(true)` and no `create`, so a regular
    /// file stands in for the device: the file must already exist, which is
    /// also what a real serial device does. This asserts the bytes that
    /// actually reached the port reassemble to the envelope, rather than only
    /// that `send_message` returned `Ok`.
    #[tokio::test]
    async fn send_message_writes_fragments_that_reassemble_to_the_envelope() {
        // Unique per run: these tests share a machine, and a fixed name would
        // let two runs read each other's file.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("octo-lora-send-{nanos}.port"));

        // `send_message` opens with `write(true)` only, so the file must
        // exist before the call — exactly as a serial device does.
        std::fs::File::create(&path).expect("create the stand-in port");

        let adapter = LoraAdapter::new(LoraConfig {
            serial_port: path.to_string_lossy().into_owned(),
            baud_rate: 9600,
            device_id: "test-lora-send".into(),
        });

        let env = DeterministicEnvelope::default();
        let wire = env.to_wire_bytes();

        let receipt = adapter
            .send_message(&adapter.domain_id("test"), &env, &[])
            .await
            .expect("send to the stand-in port");

        assert!(
            receipt.platform_message_id.starts_with("lora-"),
            "a receipt must name the platform: {receipt:?}"
        );

        let written = std::fs::read_to_string(&path).expect("read the stand-in port");
        let _ = std::fs::remove_file(&path);

        // One frame per line, and the set must be the one framing produced.
        let expected =
            fragment_frame::frame_envelope(&wire, env.envelope_id, MAX_PAYLOAD_BYTES).unwrap();
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(
            lines.len(),
            expected.len(),
            "every frame must reach the port as its own line: {written:?}"
        );
        for (got, want) in lines.iter().zip(expected.iter()) {
            assert_eq!(got, want, "the written frame must be the framed frame");
        }

        // And the frames that reached the port must reassemble to the
        // envelope — the property the send path exists to produce. This goes
        // through the same `reassemble_batch` the receive path uses, so the
        // assertion covers the bytes on the port rather than the framing call
        // that produced them.
        let raw: Vec<RawPlatformMessage> = lines
            .iter()
            .map(|line| RawPlatformMessage {
                platform_id: "lora-test".into(),
                payload: line.as_bytes().to_vec(),
                metadata: Default::default(),
            })
            .collect();
        let mut store = fragment_frame::FrameReassemblyStore::new();
        let reassembled = fragment_frame::reassemble_batch(&raw, &mut store, epoch_secs());

        assert_eq!(
            reassembled.len(),
            1,
            "the written frames must collapse into one message"
        );
        let text = std::str::from_utf8(&reassembled[0].payload)
            .expect("reassembled payload is DOT text")
            .trim();
        let decoded = LoraAdapter::decode_message(text).expect("reassembled message decodes");
        assert_eq!(
            decoded, wire,
            "the frames written to the port must reassemble to the envelope"
        );
    }
}
