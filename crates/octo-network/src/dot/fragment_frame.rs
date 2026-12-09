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
