//! Carrier frame codec for constrained carriers — RFC-0850 §8.6 + §9.
//!
//! `dot::fragment` owns §9's *structure*: the self-describing
//! [`EnvelopeFragment`] and the reassembly rules. This module owns the *wire
//! form* — how one fragment becomes a string a carrier can actually carry,
//! and how a ceiling is turned into a chunk size.
//!
//! # Why this module exists
//!
//! A DOT envelope has a fixed wire length of 282 bytes, and its `DOT/1/` text
//! frame is a fixed 382 characters. Four carriers sit below one of those
//! lengths and therefore cannot transmit a single envelope:
//!
//! | Carrier    | Ceiling     | Fixed frame it must fit |
//! | ---------- | ----------- | ----------------------- |
//! | Bluetooth  | 244 bytes   | 282 bytes               |
//! | LoRa       | 256 bytes   | 282 bytes               |
//! | Twitter    | 280 chars   | 382 chars               |
//! | Bluesky    | 300 chars   | 382 chars               |
//!
//! `dot::fragment::fragment_envelope` cannot serve any of them, because it
//! budgets **raw bytes**: it sizes a chunk as `limit - FRAGMENT_HEADER_BYTES`
//! and returns a struct, never a frame. A 176-byte chunk under Bluetooth's
//! 244-byte ceiling encodes to `6 + 4 * ceil(244 / 3) = 334` characters —
//! 90 over the ceiling. The budget has to be spent in the unit the carrier
//! actually measures.
//!
//! # The base64 inverse
//!
//! Sizing a chunk from an encoded budget is the one place this module can be
//! silently wrong, so it is stated rather than assumed. Unpadded base64 maps
//! `n` raw bytes to `4 * ceil(n / 3)` characters. Inverting that under `c`
//! characters **available after the `DOT/F/` prefix**:
//!
//! ```text
//! 4 * ceil(n / 3) <= c
//!   => ceil(n / 3) <= floor(c / 4)
//!   => n <= 3 * floor(c / 4)
//! ```
//!
//! The tempting `floor(3 * c / 4)` is **wrong** and overshoots. For `c = 6` it
//! yields `n = 4`, which encodes to `4 * ceil(4 / 3) = 8` characters — two
//! over a 6-character budget. `3 * floor(c / 4)` yields `n = 3`, which encodes
//! to 4. [`max_payload_for_frame_budget`] subtracts the prefix first and then
//! applies the correct form; `the_naive_inverse_would_overshoot` pins the
//! difference, and `the_base64_inverse_does_not_overshoot` checks every budget
//! from the minimum to 512.
//!
//! # Scope
//!
//! This module produces and parses frames. It does **not** transmit them: a
//! carrier still decides what a frame means on its own wire (a BLE
//! advertisement, an IRC `PRIVMSG` line, a tweet). §9's fragment format is
//! implemented here once, so no adapter has to invent its own — which is the
//! failure mode RFC-0850 §9 already suffered in `octo-adapter-irc`.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use std::collections::BTreeMap;

use super::adapters::RawPlatformMessage;
use super::fragment::{EnvelopeFragment, FragmentError, FRAGMENT_HEADER_BYTES};

/// The §8.6 fragment-mode prefix. A frame is `DOT/F/{base64}`.
pub const FRAGMENT_FRAME_PREFIX: &str = "DOT/F/";

/// Serialized fragment header length, in raw bytes.
///
/// §9.1's field order is `envelope_id`, `fragment_index`, `fragment_total`,
/// `envelope_hash` — which is what [`encode_fragment_wire`] writes. Note that
/// [`EnvelopeFragment`] declares its Rust fields in a different order
/// (`envelope_hash` first); Rust field order is not a wire format, so the two
/// are allowed to differ, but the wire order here is §9.1's.
pub const FRAGMENT_WIRE_HEADER_BYTES: usize = FRAGMENT_HEADER_BYTES;

/// Minimum frame budget that can carry any payload at all.
///
/// `DOT/F/` (6) plus the base64 of a 69-byte header-plus-one-byte-payload
/// (4 * ceil(69 / 3) = 92) is 98 characters. A budget below that cannot carry
/// a single byte of payload.
pub const MIN_FRAME_BUDGET: usize = FRAGMENT_FRAME_PREFIX.len() + 92;

/// Serialize a fragment to its canonical raw byte form (§9.1 field order).
pub fn encode_fragment_wire(fragment: &EnvelopeFragment) -> Vec<u8> {
    let mut buf = Vec::with_capacity(FRAGMENT_WIRE_HEADER_BYTES + fragment.payload.len());
    buf.extend_from_slice(&fragment.envelope_id);
    buf.extend_from_slice(&fragment.fragment_index.to_be_bytes());
    buf.extend_from_slice(&fragment.fragment_total.to_be_bytes());
    buf.extend_from_slice(&fragment.envelope_hash);
    buf.extend_from_slice(&fragment.payload);
    buf
}

/// Parse a fragment from its canonical raw byte form.
///
/// Fails closed on a short header, a zero `fragment_total`, or an index at or
/// beyond the total — the same three conditions §9.2's rules make
/// unrepresentable.
pub fn decode_fragment_wire(bytes: &[u8]) -> Result<EnvelopeFragment, FragmentError> {
    if bytes.len() < FRAGMENT_WIRE_HEADER_BYTES {
        return Err(FragmentError::TruncatedFragment {
            expected: FRAGMENT_WIRE_HEADER_BYTES,
            got: bytes.len(),
        });
    }

    let mut envelope_id = [0u8; 32];
    envelope_id.copy_from_slice(&bytes[0..32]);

    let fragment_index = u16::from_be_bytes([bytes[32], bytes[33]]);
    let fragment_total = u16::from_be_bytes([bytes[34], bytes[35]]);

    let mut envelope_hash = [0u8; 32];
    envelope_hash.copy_from_slice(&bytes[36..68]);

    if fragment_total == 0 {
        return Err(FragmentError::ZeroFragmentTotal);
    }
    if fragment_index >= fragment_total {
        return Err(FragmentError::IndexOutOfRange {
            index: fragment_index,
            total: fragment_total,
        });
    }

    Ok(EnvelopeFragment {
        envelope_hash,
        envelope_id,
        fragment_index,
        fragment_total,
        payload: bytes[FRAGMENT_WIRE_HEADER_BYTES..].to_vec(),
    })
}

/// Render a fragment as a §8.6 `DOT/F/{base64}` frame.
///
/// Base64 is ASCII, so the frame's character count equals its byte count. That
/// is what lets one budget type serve both the byte-ceiling carriers
/// (Bluetooth, LoRa) and the character-ceiling carriers (Twitter, Bluesky).
pub fn encode_fragment_frame(fragment: &EnvelopeFragment) -> String {
    let wire = encode_fragment_wire(fragment);
    format!("{FRAGMENT_FRAME_PREFIX}{}", URL_SAFE_NO_PAD.encode(&wire))
}

/// Parse a §8.6 `DOT/F/{base64}` frame.
pub fn decode_fragment_frame(text: &str) -> Result<EnvelopeFragment, FragmentError> {
    let b64 = text
        .trim()
        .strip_prefix(FRAGMENT_FRAME_PREFIX)
        .ok_or(FragmentError::MalformedFrame("missing DOT/F/ prefix"))?;
    let wire = URL_SAFE_NO_PAD
        .decode(b64)
        .map_err(|_| FragmentError::MalformedFrame("base64 decode failed"))?;
    decode_fragment_wire(&wire)
}

/// Characters a frame occupies for `raw_len` raw bytes, including the prefix.
pub fn frame_len_for_raw(raw_len: usize) -> usize {
    FRAGMENT_FRAME_PREFIX.len() + encoded_len(raw_len)
}

/// Characters `raw_len` raw bytes occupy once base64-encoded, without a prefix.
pub fn encoded_len(raw_len: usize) -> usize {
    4 * raw_len.div_ceil(3)
}

/// The largest fragment payload that fits a frame budget.
///
/// `frame_budget` is in **encoded frame characters**, which is the unit every
/// constrained carrier's ceiling is stated in — bytes for a byte-ceiling
/// carrier, characters for a character-ceiling carrier, and the two coincide
/// because base64 is ASCII.
///
/// See the module docs for why this is `3 * floor(c / 4)` and not
/// `floor(3 * c / 4)`.
pub fn max_payload_for_frame_budget(frame_budget: usize) -> Result<usize, FragmentError> {
    if frame_budget < MIN_FRAME_BUDGET {
        return Err(FragmentError::FrameBudgetTooSmall {
            frame_budget,
            minimum: MIN_FRAME_BUDGET,
        });
    }
    let available = frame_budget - FRAGMENT_FRAME_PREFIX.len();
    let max_raw = 3 * (available / 4);
    // `max_raw` counts the header too; a budget that clears MIN_FRAME_BUDGET
    // always leaves at least one payload byte, but the subtraction is checked
    // rather than assumed so a future constant change fails here instead of
    // underflowing.
    max_raw
        .checked_sub(FRAGMENT_WIRE_HEADER_BYTES)
        .filter(|payload| *payload > 0)
        .ok_or(FragmentError::FrameBudgetTooSmall {
            frame_budget,
            minimum: MIN_FRAME_BUDGET,
        })
}

/// Split an envelope's wire bytes into fragments sized for a frame budget.
///
/// `envelope_id` is the envelope's own id (the `DeterministicEnvelope` wire
/// field), and `envelope_hash` is BLAKE3-256 over the complete envelope, per
/// §9.1. The hash is what makes reassembly self-verifying: a reordered,
/// dropped or substituted fragment cannot reassemble to something that passes.
pub fn fragment_envelope_for_frame_budget(
    envelope_wire: &[u8],
    envelope_id: [u8; 32],
    frame_budget: usize,
) -> Result<Vec<EnvelopeFragment>, FragmentError> {
    let max_payload = max_payload_for_frame_budget(frame_budget)?;
    let envelope_hash = *blake3::hash(envelope_wire).as_bytes();

    let fragment_total = if envelope_wire.is_empty() {
        1u16
    } else {
        let count = envelope_wire.len().div_ceil(max_payload);
        if count > u16::MAX as usize {
            return Err(FragmentError::PayloadTooLarge {
                payload_size: envelope_wire.len(),
                max_allowed: max_payload * u16::MAX as usize,
            });
        }
        count as u16
    };

    let mut fragments = Vec::with_capacity(fragment_total as usize);
    if envelope_wire.is_empty() {
        fragments.push(EnvelopeFragment {
            envelope_hash,
            envelope_id,
            fragment_index: 0,
            fragment_total,
            payload: Vec::new(),
        });
    } else {
        for (index, chunk) in envelope_wire.chunks(max_payload).enumerate() {
            fragments.push(EnvelopeFragment {
                envelope_hash,
                envelope_id,
                fragment_index: index as u16,
                fragment_total,
                payload: chunk.to_vec(),
            });
        }
    }

    Ok(fragments)
}

/// Split an envelope into ready-to-send `DOT/F/` frames.
///
/// This is the turnkey entry point for a constrained adapter: hand it the
/// envelope's wire bytes and the carrier's ceiling, get back the frames to put
/// on the wire, in order.
pub fn frame_envelope(
    envelope_wire: &[u8],
    envelope_id: [u8; 32],
    frame_budget: usize,
) -> Result<Vec<String>, FragmentError> {
    Ok(
        fragment_envelope_for_frame_budget(envelope_wire, envelope_id, frame_budget)?
            .iter()
            .map(encode_fragment_frame)
            .collect(),
    )
}

/// Collects `DOT/F/` frames and yields the envelope once every fragment has
/// arrived.
///
/// Wraps [`super::fragment::ReassemblyState`] so a carrier only has to push
/// frame strings in. Frames may arrive in any order and may be duplicated; a
/// frame whose id or hash disagrees with the ones already collected is
/// rejected rather than merged.
pub struct FrameReassembler {
    state: super::fragment::ReassemblyState,
}

impl FrameReassembler {
    /// Start reassembly from the first frame to arrive, at `now` epoch seconds.
    pub fn new(frame: &str, now: u64) -> Result<Self, FragmentError> {
        let fragment = decode_fragment_frame(frame)?;
        Ok(Self {
            state: super::fragment::ReassemblyState::new(fragment, now),
        })
    }

    /// Feed one frame. Returns `Ok(true)` when the set is complete.
    pub fn add_frame(&mut self, frame: &str) -> Result<bool, FragmentError> {
        let fragment = decode_fragment_frame(frame)?;
        self.state.add_fragment(fragment)
    }

    /// Whether the partial set has outlived `timeout`.
    pub fn is_expired(&self, now: u64, timeout: std::time::Duration) -> bool {
        self.state.is_expired(now, timeout)
    }

    /// The reassembled envelope wire bytes, verified against `envelope_hash`.
    pub fn finalize(&self) -> Result<Vec<u8>, FragmentError> {
        self.state.finalize()
    }

    /// Fragments collected so far.
    pub fn received_count(&self) -> usize {
        self.state.received_count()
    }

    /// The `envelope_id` every fragment in this set must share.
    pub fn envelope_id(&self) -> [u8; 32] {
        self.state.envelope_id()
    }
}

/// Default reassembly timeout: §9.2 rule 3's default.
pub const DEFAULT_REASSEMBLY_TIMEOUT_SECS: u64 = 30;

/// Default bound on concurrently reassembling envelopes.
///
/// `envelope_id` is attacker-controlled, so an unbounded map keyed by it is a
/// memory-exhaustion vector: §9.2's timeout bounds how long an entry lives,
/// not how many a flood can create inside the window.
pub const DEFAULT_MAX_PENDING_ENVELOPES: usize = 256;

/// Collects `DOT/F/` frames for many envelopes at once, with §9.2's timeout
/// and a bound on how many may be pending.
///
/// Keyed by `envelope_id` in a `BTreeMap`, so iteration is deterministic and
/// no two envelopes can share partial state.
pub struct FrameReassemblyStore {
    entries: BTreeMap<[u8; 32], FrameReassembler>,
    timeout_secs: u64,
    capacity: usize,
}

impl FrameReassemblyStore {
    /// A store with §9.2's 30-second default timeout and the default bound.
    pub fn new() -> Self {
        Self::with_limits(
            DEFAULT_REASSEMBLY_TIMEOUT_SECS,
            DEFAULT_MAX_PENDING_ENVELOPES,
        )
    }

    /// A store with an explicit timeout and pending-envelope bound.
    pub fn with_limits(timeout_secs: u64, capacity: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            timeout_secs,
            capacity: capacity.max(1),
        }
    }

    /// Drop every partial set that has outlived the timeout (§9.2 rule 4).
    /// Returns how many were discarded.
    pub fn evict_expired(&mut self, now: u64) -> usize {
        let timeout = std::time::Duration::from_secs(self.timeout_secs);
        let expired: Vec<[u8; 32]> = self
            .entries
            .iter()
            .filter(|(_, r)| r.is_expired(now, timeout))
            .map(|(id, _)| *id)
            .collect();
        for id in &expired {
            self.entries.remove(id);
        }
        expired.len()
    }

    /// Feed one frame. Returns the reassembled envelope wire bytes once the
    /// set is complete, otherwise `None`.
    ///
    /// A frame for an envelope not already tracked is refused when the store
    /// is at capacity, rather than evicting an in-flight set: a flood of
    /// distinct ids must not be able to discard a legitimate partial
    /// reassembly.
    pub fn ingest(&mut self, frame: &str, now: u64) -> Result<Option<Vec<u8>>, FragmentError> {
        self.evict_expired(now);

        let id = decode_fragment_frame(frame)?.envelope_id;

        if self.entries.contains_key(&id) {
            self.entries
                .get_mut(&id)
                .expect("presence was just checked")
                .add_frame(frame)?;
        } else {
            if self.entries.len() >= self.capacity {
                return Err(FragmentError::TooManyPending {
                    capacity: self.capacity,
                });
            }
            // `new` decodes and stores the first fragment, so the frame is not
            // fed twice.
            self.entries.insert(id, FrameReassembler::new(frame, now)?);
        }

        let entry = self.entries.get(&id).expect("entry is present");
        match entry.finalize() {
            Ok(bytes) => {
                self.entries.remove(&id);
                Ok(Some(bytes))
            }
            // Incomplete: keep the partial set and await more frames.
            Err(FragmentError::ReassemblyTimeout { .. }) => Ok(None),
            // A set that is complete but fails integrity must not linger.
            Err(e) => {
                self.entries.remove(&id);
                Err(e)
            }
        }
    }

    /// Envelopes currently awaiting more fragments.
    pub fn pending(&self) -> usize {
        self.entries.len()
    }
}

impl Default for FrameReassemblyStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Render reassembled envelope wire bytes as a §8.6 `DOT/1/` text frame.
///
/// This is what lets `canonicalize` stay unchanged: it already strips the
/// `DOT/1/` prefix and base64-decodes, so a reassembled envelope reaches the
/// existing verification path rather than a new one.
pub fn encode_envelope_frame(envelope_wire: &[u8]) -> String {
    format!("DOT/1/{}", URL_SAFE_NO_PAD.encode(envelope_wire))
}

/// Reassemble a batch of platform messages, passing through anything that is
/// not a `DOT/F/` fragment.
///
/// Fragments are grouped by `envelope_id` through `store`; a completed set
/// becomes one `RawPlatformMessage` carrying a `DOT/1/` frame, and the
/// fragment messages that produced it are consumed. Everything else — an
/// already-complete `DOT/1/` frame, or text that is not DOT at all — is
/// returned unchanged rather than dropped, so a carrier that mixes DOT and
/// ordinary posts does not lose the ordinary ones.
pub fn reassemble_batch(
    messages: &[RawPlatformMessage],
    store: &mut FrameReassemblyStore,
    now: u64,
) -> Vec<RawPlatformMessage> {
    let mut out = Vec::with_capacity(messages.len());

    for message in messages {
        let text = match std::str::from_utf8(&message.payload) {
            Ok(text) => text.trim(),
            Err(_) => {
                out.push(message.clone());
                continue;
            }
        };

        if !text.starts_with(FRAGMENT_FRAME_PREFIX) {
            out.push(message.clone());
            continue;
        }

        match store.ingest(text, now) {
            Ok(Some(wire)) => {
                let mut reassembled = message.clone();
                reassembled.payload = encode_envelope_frame(&wire).into_bytes();
                out.push(reassembled);
            }
            // Still awaiting fragments: consume this message rather than
            // emitting a frame `canonicalize` cannot parse.
            Ok(None) => {}
            // A malformed or foreign fragment is not silently merged; it is
            // dropped, because emitting it would reach `canonicalize` and fail
            // there with a less specific error.
            Err(_) => {}
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot::envelope::DeterministicEnvelope;

    /// The fixed envelope wire length. If this changes, every constrained
    /// carrier's frame count changes with it.
    const ENVELOPE_WIRE_LEN: usize = 282;

    fn envelope_wire() -> Vec<u8> {
        DeterministicEnvelope::default().to_wire_bytes()
    }

    #[test]
    fn the_envelope_wire_length_is_the_fixed_282() {
        assert_eq!(envelope_wire().len(), ENVELOPE_WIRE_LEN);
    }

    #[test]
    fn the_base64_inverse_does_not_overshoot() {
        // The property that makes the sizing correct: for every budget, a
        // fragment carrying `max_payload` bytes encodes to a frame that fits.
        for budget in MIN_FRAME_BUDGET..512 {
            let max_payload = max_payload_for_frame_budget(budget).unwrap();
            let frame_len = frame_len_for_raw(FRAGMENT_WIRE_HEADER_BYTES + max_payload);
            assert!(
                frame_len <= budget,
                "budget {budget}: a max-size fragment encodes to {frame_len} chars"
            );
        }
    }

    #[test]
    fn the_naive_inverse_would_overshoot() {
        // Documents why `3 * floor(c / 4)` is used: the tempting
        // `floor(3 * c / 4)` over-allocates on budgets that are not
        // multiples of 4. Both are evaluated on the characters available
        // *after* the `DOT/F/` prefix, which is the quantity the inverse
        // actually applies to.
        let available = 6;
        let naive = (3 * available) / 4;
        let correct = 3 * (available / 4);
        assert!(
            encoded_len(naive) > available,
            "naive {naive} encodes to {} chars, over {available}",
            encoded_len(naive)
        );
        assert!(
            encoded_len(correct) <= available,
            "correct {correct} encodes to {} chars, within {available}",
            encoded_len(correct)
        );
    }

    #[test]
    fn the_wire_layout_matches_rfc_0850_section_9_5() {
        // The round-trip tests share one encoder and one decoder, so they
        // cannot catch a layout change: reordering the fields on both sides
        // still round-trips and still fails to interoperate. This asserts the
        // absolute offsets §9.5 fixes, so a reorder fails here.
        let fragment = EnvelopeFragment {
            envelope_id: [0xAA; 32],
            fragment_index: 0x0102,
            fragment_total: 0x0304,
            envelope_hash: [0xBB; 32],
            payload: vec![0xCC, 0xDD],
        };
        let wire = encode_fragment_wire(&fragment);

        assert_eq!(wire.len(), FRAGMENT_WIRE_HEADER_BYTES + 2);
        assert_eq!(&wire[0..32], &[0xAA; 32], "envelope_id at 0..32");
        assert_eq!(&wire[32..34], &[0x01, 0x02], "fragment_index, big-endian");
        assert_eq!(&wire[34..36], &[0x03, 0x04], "fragment_total, big-endian");
        assert_eq!(&wire[36..68], &[0xBB; 32], "envelope_hash at 36..68");
        assert_eq!(&wire[68..], &[0xCC, 0xDD], "payload follows the header");
    }

    #[test]
    fn the_store_reassembles_across_ingest_calls() {
        let wire = envelope_wire();
        let frames = frame_envelope(&wire, [11u8; 32], 280).unwrap();

        let mut store = FrameReassemblyStore::new();
        assert!(store.ingest(&frames[0], 0).unwrap().is_none());
        assert_eq!(store.pending(), 1);

        let mut completed = None;
        for frame in &frames[1..] {
            if let Some(bytes) = store.ingest(frame, 0).unwrap() {
                completed = Some(bytes);
            }
        }
        assert_eq!(completed.unwrap(), wire);
        assert_eq!(store.pending(), 0, "a completed set is removed");
    }

    #[test]
    fn the_store_does_not_mix_two_envelopes() {
        let wire = envelope_wire();
        let a = frame_envelope(&wire, [1u8; 32], 280).unwrap();
        let b = frame_envelope(&wire, [2u8; 32], 280).unwrap();

        let mut store = FrameReassemblyStore::new();
        // Interleave, so a store that ignored envelope_id would corrupt both.
        for i in 0..a.len() {
            store.ingest(&a[i], 0).unwrap();
            store.ingest(&b[i], 0).unwrap();
        }
        assert_eq!(store.pending(), 0, "both sets completed");
    }

    #[test]
    fn an_expired_partial_set_is_discarded() {
        let wire = envelope_wire();
        let frames = frame_envelope(&wire, [12u8; 32], 280).unwrap();

        let mut store = FrameReassemblyStore::with_limits(30, 8);
        store.ingest(&frames[0], 0).unwrap();
        assert_eq!(store.pending(), 1);

        // §9.2 rule 4: partial reassembly is discarded on timeout.
        assert_eq!(store.evict_expired(31), 1);
        assert_eq!(store.pending(), 0);
    }

    #[test]
    fn the_store_refuses_a_new_envelope_at_capacity() {
        let wire = envelope_wire();
        let first = frame_envelope(&wire, [21u8; 32], 280).unwrap();
        let second = frame_envelope(&wire, [22u8; 32], 280).unwrap();

        let mut store = FrameReassemblyStore::with_limits(30, 1);
        store.ingest(&first[0], 0).unwrap();
        assert!(matches!(
            store.ingest(&second[0], 0),
            Err(FragmentError::TooManyPending { capacity: 1 })
        ));
        // The in-flight set must survive a refused frame.
        assert_eq!(store.pending(), 1);
    }

    #[test]
    fn reassemble_batch_turns_frames_into_a_dot1_message() {
        let wire = envelope_wire();
        let frames = frame_envelope(&wire, [31u8; 32], 280).unwrap();
        let messages: Vec<RawPlatformMessage> = frames
            .iter()
            .map(|f| RawPlatformMessage {
                platform_id: "post".into(),
                payload: f.clone().into_bytes(),
                metadata: Default::default(),
            })
            .collect();

        let mut store = FrameReassemblyStore::new();
        let out = reassemble_batch(&messages, &mut store, 0);

        assert_eq!(out.len(), 1, "fragments collapse into one message");
        let text = String::from_utf8(out[0].payload.clone()).unwrap();
        assert!(text.starts_with("DOT/1/"), "canonicalize parses DOT/1/");
        assert_eq!(decode_dot1(&text), wire);
    }

    #[test]
    fn reassemble_batch_passes_through_non_fragment_messages() {
        let mut store = FrameReassemblyStore::new();
        let messages = vec![
            RawPlatformMessage {
                platform_id: "a".into(),
                payload: b"DOT/1/AAAA".to_vec(),
                metadata: Default::default(),
            },
            RawPlatformMessage {
                platform_id: "b".into(),
                payload: b"just an ordinary post".to_vec(),
                metadata: Default::default(),
            },
        ];
        let out = reassemble_batch(&messages, &mut store, 0);
        assert_eq!(out.len(), 2, "nothing that is not a fragment is dropped");
        assert_eq!(out[0].payload, b"DOT/1/AAAA");
    }

    #[test]
    fn reassemble_batch_holds_an_incomplete_set() {
        let wire = envelope_wire();
        let frames = frame_envelope(&wire, [41u8; 32], 280).unwrap();
        let messages = vec![RawPlatformMessage {
            platform_id: "post".into(),
            payload: frames[0].clone().into_bytes(),
            metadata: Default::default(),
        }];

        let mut store = FrameReassemblyStore::new();
        let out = reassemble_batch(&messages, &mut store, 0);

        assert!(
            out.is_empty(),
            "an incomplete fragment must not reach canonicalize"
        );
        assert_eq!(store.pending(), 1);
    }

    /// The decode `canonicalize` already performs, restated so the batch
    /// output is proven parseable rather than assumed to be.
    fn decode_dot1(text: &str) -> Vec<u8> {
        let b64 = text.trim().strip_prefix("DOT/1/").expect("DOT/1/ prefix");
        URL_SAFE_NO_PAD.decode(b64).expect("base64 decodes")
    }

    #[test]
    fn a_budget_below_the_minimum_is_refused() {
        assert!(matches!(
            max_payload_for_frame_budget(MIN_FRAME_BUDGET - 1),
            Err(FragmentError::FrameBudgetTooSmall { .. })
        ));
        assert!(max_payload_for_frame_budget(MIN_FRAME_BUDGET).is_ok());
    }

    #[test]
    fn wire_round_trips() {
        let fragments =
            fragment_envelope_for_frame_budget(&envelope_wire(), [7u8; 32], 244).unwrap();
        for fragment in &fragments {
            let wire = encode_fragment_wire(fragment);
            assert_eq!(decode_fragment_wire(&wire).unwrap(), *fragment);
        }
    }

    #[test]
    fn frame_round_trips() {
        let frames = frame_envelope(&envelope_wire(), [7u8; 32], 244).unwrap();
        for frame in &frames {
            let fragment = decode_fragment_frame(frame).unwrap();
            assert_eq!(&encode_fragment_frame(&fragment), frame);
        }
    }

    #[test]
    fn every_frame_fits_the_budget_it_was_built_for() {
        for budget in [244usize, 256, 280, 300] {
            let frames = frame_envelope(&envelope_wire(), [9u8; 32], budget).unwrap();
            assert!(!frames.is_empty());
            for frame in &frames {
                assert_eq!(frame.chars().count(), frame.len());
                assert!(
                    frame.len() <= budget,
                    "budget {budget}: frame is {} chars",
                    frame.len()
                );
            }
        }
    }

    #[test]
    fn the_four_constrained_carriers_are_reachable() {
        // The whole point of the module: each of the four carriers that cannot
        // carry a bare envelope can carry it as fragments.
        for (carrier, budget) in [
            ("bluetooth", 244usize),
            ("lora", 256),
            ("twitter", 280),
            ("bluesky", 300),
        ] {
            let frames = frame_envelope(&envelope_wire(), [3u8; 32], budget)
                .unwrap_or_else(|e| panic!("{carrier} at {budget}: {e:?}"));
            assert!(frames.len() >= 2, "{carrier} needs more than one frame");
        }
    }

    #[test]
    fn frames_reassemble_to_the_original_envelope() {
        for budget in [244usize, 256, 280, 300] {
            let wire = envelope_wire();
            let frames = frame_envelope(&wire, [5u8; 32], budget).unwrap();

            let mut reassembler = FrameReassembler::new(&frames[0], 0).unwrap();
            for frame in &frames[1..] {
                reassembler.add_frame(frame).unwrap();
            }
            assert_eq!(reassembler.finalize().unwrap(), wire, "budget {budget}");
        }
    }

    #[test]
    fn out_of_order_and_duplicated_frames_still_reassemble() {
        let wire = envelope_wire();
        let frames = frame_envelope(&wire, [5u8; 32], 244).unwrap();

        let mut reassembler = FrameReassembler::new(&frames[1], 0).unwrap();
        reassembler.add_frame(&frames[1]).unwrap(); // duplicate
        for frame in frames.iter().skip(2) {
            reassembler.add_frame(frame).unwrap();
        }
        reassembler.add_frame(&frames[0]).unwrap();
        assert_eq!(reassembler.finalize().unwrap(), wire);
    }

    #[test]
    fn a_substituted_fragment_fails_integrity() {
        let wire = envelope_wire();
        let mut frames = frame_envelope(&wire, [5u8; 32], 244).unwrap();

        // Swap one frame for a frame of a different envelope.
        let other = frame_envelope(&envelope_wire(), [6u8; 32], 244).unwrap();
        frames[1] = other[1].clone();

        let mut reassembler = FrameReassembler::new(&frames[0], 0).unwrap();
        let result = reassembler.add_frame(&frames[1]);
        assert!(
            matches!(result, Err(FragmentError::IntegrityMismatch { .. })),
            "a foreign fragment must not merge, got {result:?}"
        );
    }

    #[test]
    fn a_truncated_wire_fragment_is_refused() {
        let fragment =
            &fragment_envelope_for_frame_budget(&envelope_wire(), [1u8; 32], 244).unwrap()[0];
        let wire = encode_fragment_wire(fragment);
        assert!(matches!(
            decode_fragment_wire(&wire[..FRAGMENT_WIRE_HEADER_BYTES - 1]),
            Err(FragmentError::TruncatedFragment { .. })
        ));
    }

    #[test]
    fn a_frame_without_the_prefix_is_refused() {
        assert!(matches!(
            decode_fragment_frame("DOT/1/AAAA"),
            Err(FragmentError::MalformedFrame(_))
        ));
    }

    #[test]
    fn an_index_beyond_the_total_is_refused() {
        let mut wire = vec![0u8; FRAGMENT_WIRE_HEADER_BYTES];
        wire[32..34].copy_from_slice(&5u16.to_be_bytes()); // index 5
        wire[34..36].copy_from_slice(&3u16.to_be_bytes()); // total 3
        assert!(matches!(
            decode_fragment_wire(&wire),
            Err(FragmentError::IndexOutOfRange { index: 5, total: 3 })
        ));
    }

    #[test]
    fn a_zero_total_is_refused() {
        let wire = vec![0u8; FRAGMENT_WIRE_HEADER_BYTES];
        assert!(matches!(
            decode_fragment_wire(&wire),
            Err(FragmentError::ZeroFragmentTotal)
        ));
    }
}
