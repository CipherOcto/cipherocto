//! DOT Envelope Fragmentation — RFC-0850 §9
//!
//! Splits a DOT message into carrier-sized fragments and reassembles them.
//!
//! A fragment is self-describing: it carries a set id, its index and the total
//! count, so a receiver reassembles from the fragments alone and needs nothing
//! from the carrier's own ordering, threading or metadata.
//!
//! # What this module does and does not verify
//!
//! It does **not** carry a hash of the whole message. A hash here was redundant
//! and expensive:
//!
//! - **Redundant.** A reassembled message is verified downstream by
//!   [`crate::dot::envelope::DeterministicEnvelope::verify`], which recomputes
//!   `envelope_id` from the envelope's own fields *and* checks the Ed25519
//!   signature over them. An unkeyed BLAKE3 hash over the same bytes is a
//!   strictly weaker check of the same property, so it added no security — only
//!   an earlier failure point.
//! - **Expensive.** The 32-byte hash plus the 32-byte id made the header 68
//!   bytes, which base64-encodes to 98 characters. On Bluetooth's 244-character
//!   budget that is 40% of every frame spent on header, and it forced three
//!   frames where two suffice.
//!
//! The header is therefore **20 bytes**: a 16-byte set id, a big-endian `u16`
//! index and a big-endian `u16` total.
//!
//! # Why the set id is truncated, and why 16 bytes
//!
//! The set id groups fragments belonging to one message. It is the first 16
//! bytes of `envelope_id`, which is itself a BLAKE3-256 over the envelope's
//! canonical fields — so it is not attacker-chosen, only attacker-grindable.
//!
//! 128 bits makes a collision require ~2^128 BLAKE3 evaluations, which is not
//! reachable. This matters because a collision is not merely a correctness
//! bug: two messages sharing a set id would merge into one partial set, and the
//! merged bytes would then fail [`crate::dot::envelope::DeterministicEnvelope::from_wire_bytes`]
//! and `verify`. The scheme fails closed, but a reachable collision would turn
//! that into a denial-of-service against an in-flight message, so the bound is
//! chosen so the collision is unreachable rather than merely unlikely.
//!
//! A shorter id (8 bytes) would also have kept every carrier at the same frame
//! count — the 282-byte envelope needs two frames under any header from 12 to
//! 68 bytes on Bluetooth, LoRa, Twitter and Bluesky. 16 bytes buys the
//! collision margin for free, so there is no reason to take the smaller one.

use std::collections::BTreeMap;
use std::time::Duration;

/// Bytes of `envelope_id` retained as the fragment set id.
pub const SET_ID_BYTES: usize = 16;

/// Fragment header size: set_id(16) + index(2) + total(2) = 20 bytes.
pub const FRAGMENT_HEADER_BYTES: usize = SET_ID_BYTES + 2 + 2;

/// Derive the set id for a message from its `envelope_id`.
///
/// Truncation, not a separate hash: the set id must be derivable from the
/// `envelope_id` a receiver already has, so a fragment needs no side channel to
/// be matched to its message.
pub fn set_id_from_envelope_id(envelope_id: &[u8; 32]) -> [u8; SET_ID_BYTES] {
    let mut set_id = [0u8; SET_ID_BYTES];
    set_id.copy_from_slice(&envelope_id[..SET_ID_BYTES]);
    set_id
}

/// Self-describing fragment header (20 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeFragment {
    /// Groups fragments belonging to one message. See [`set_id_from_envelope_id`].
    pub set_id: [u8; SET_ID_BYTES],
    /// Fragment index (0-based)
    pub fragment_index: u16,
    /// Total number of fragments
    pub fragment_total: u16,
    /// Fragment payload (variable length)
    pub payload: Vec<u8>,
}

/// Errors during fragmentation or reassembly
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FragmentError {
    /// Payload exceeds what the carrier can carry after the header is subtracted
    PayloadTooLarge {
        payload_size: usize,
        max_allowed: usize,
    },
    /// Fragment index out of range (>= fragment_total)
    IndexOutOfRange { index: u16, total: u16 },
    /// Fragment total is zero
    ZeroFragmentTotal,
    /// A fragment's set id disagrees with the set already being collected
    IntegrityMismatch {
        expected: [u8; SET_ID_BYTES],
        actual: [u8; SET_ID_BYTES],
    },
    /// Reassembly timed out with incomplete fragments
    ReassemblyTimeout { received: usize, total: usize },
    /// Fragment total mismatch: fragment claims a different total than expected
    TotalMismatch { expected: u16, actual: u16 },
    /// A serialized fragment is shorter than the fixed §9.1 header
    TruncatedFragment { expected: usize, got: usize },
    /// A `DOT/F/` frame could not be parsed (missing prefix, bad base64)
    MalformedFrame(&'static str),
    /// The carrier's frame budget cannot hold a header plus one payload byte
    FrameBudgetTooSmall { frame_budget: usize, minimum: usize },
    /// The reassembly store is already tracking its maximum number of
    /// envelopes, so a frame for an untracked one is refused
    TooManyPending { capacity: usize },
    /// A complete set reassembled to bytes that are not a DOT message
    NotADotMessage { reason: &'static str },
}

/// Track partial reassembly state with timeout support.
pub struct ReassemblyState {
    /// Collected fragments by index
    pub fragments: BTreeMap<u16, EnvelopeFragment>,
    /// Expected total fragments
    pub fragment_total: u16,
    /// Timestamp of first fragment arrival (epoch seconds)
    pub started_at: u64,
    /// Identity every later fragment is checked against.
    ///
    /// Held explicitly rather than read back out of `fragments[&0]`: frames
    /// arrive in any order, so index 0 is not necessarily present, and
    /// indexing a `BTreeMap` by a missing key panics.
    set_id: [u8; SET_ID_BYTES],
}

impl ReassemblyState {
    /// Create new reassembly state from the first fragment.
    pub fn new(fragment: EnvelopeFragment, now: u64) -> Self {
        let fragment_total = fragment.fragment_total;
        let set_id = fragment.set_id;
        let mut fragments = BTreeMap::new();
        fragments.insert(fragment.fragment_index, fragment);
        Self {
            fragments,
            fragment_total,
            started_at: now,
            set_id,
        }
    }

    /// Add a fragment to the reassembly state.
    /// Returns Ok(true) if reassembly is complete, Ok(false) if more fragments needed.
    pub fn add_fragment(&mut self, fragment: EnvelopeFragment) -> Result<bool, FragmentError> {
        if fragment.fragment_total != self.fragment_total {
            return Err(FragmentError::TotalMismatch {
                expected: self.fragment_total,
                actual: fragment.fragment_total,
            });
        }
        if fragment.fragment_index >= self.fragment_total {
            return Err(FragmentError::IndexOutOfRange {
                index: fragment.fragment_index,
                total: self.fragment_total,
            });
        }
        if fragment.set_id != self.set_id {
            return Err(FragmentError::IntegrityMismatch {
                expected: self.set_id,
                actual: fragment.set_id,
            });
        }
        self.fragments.insert(fragment.fragment_index, fragment);
        Ok(self.fragments.len() == self.fragment_total as usize)
    }

    /// Check if reassembly has timed out.
    pub fn is_expired(&self, now: u64, timeout: Duration) -> bool {
        now.saturating_sub(self.started_at) >= timeout.as_secs()
    }

    /// Concatenate the collected fragments in `fragment_index` order.
    ///
    /// Returns [`FragmentError::ReassemblyTimeout`] when the set is not yet
    /// complete. This performs **no integrity check**: see the module docs for
    /// why the hash was removed and where verification actually happens.
    pub fn finalize(&self) -> Result<Vec<u8>, FragmentError> {
        if self.fragments.len() != self.fragment_total as usize {
            return Err(FragmentError::ReassemblyTimeout {
                received: self.fragments.len(),
                total: self.fragment_total as usize,
            });
        }
        // `BTreeMap` iterates in key order, so this is `fragment_index` order.
        let mut result = Vec::with_capacity(
            self.fragments
                .values()
                .map(|f| f.payload.len())
                .sum::<usize>(),
        );
        for fragment in self.fragments.values() {
            result.extend_from_slice(&fragment.payload);
        }
        Ok(result)
    }

    /// Number of fragments collected so far.
    pub fn received_count(&self) -> usize {
        self.fragments.len()
    }

    /// The set id every fragment in this set must share.
    pub fn set_id(&self) -> [u8; SET_ID_BYTES] {
        self.set_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_payload(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i % 256) as u8).collect()
    }

    /// Split `payload` into fragments of `per_fragment` bytes, as the frame
    /// codec does, without going through a carrier budget.
    fn split(
        payload: &[u8],
        set_id: [u8; SET_ID_BYTES],
        per_fragment: usize,
    ) -> Vec<EnvelopeFragment> {
        let total = payload.len().div_ceil(per_fragment).max(1) as u16;
        payload
            .chunks(per_fragment)
            .enumerate()
            .map(|(i, chunk)| EnvelopeFragment {
                set_id,
                fragment_index: i as u16,
                fragment_total: total,
                payload: chunk.to_vec(),
            })
            .collect()
    }

    #[test]
    fn the_header_is_twenty_bytes() {
        assert_eq!(FRAGMENT_HEADER_BYTES, 20);
        assert_eq!(SET_ID_BYTES, 16);
    }

    #[test]
    fn the_set_id_truncates_the_envelope_id() {
        let mut envelope_id = [0u8; 32];
        envelope_id[..16].copy_from_slice(&[0xAA; 16]);
        envelope_id[16..].copy_from_slice(&[0xBB; 16]);
        assert_eq!(set_id_from_envelope_id(&envelope_id), [0xAA; 16]);
    }

    #[test]
    fn fragments_reassemble_in_index_order() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);
        assert_eq!(fragments.len(), 4);

        let mut state = ReassemblyState::new(fragments[0].clone(), 0);
        for fragment in &fragments[1..] {
            state.add_fragment(fragment.clone()).unwrap();
        }
        assert_eq!(state.finalize().unwrap(), payload);
    }

    #[test]
    fn an_incomplete_set_does_not_finalize() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let mut state = ReassemblyState::new(fragments[0].clone(), 0);
        state.add_fragment(fragments[1].clone()).unwrap();
        assert!(matches!(
            state.finalize(),
            Err(FragmentError::ReassemblyTimeout {
                received: 2,
                total: 4
            })
        ));
    }

    #[test]
    fn out_of_order_fragments_reassemble() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let mut state = ReassemblyState::new(fragments[3].clone(), 0);
        state.add_fragment(fragments[2].clone()).unwrap();
        state.add_fragment(fragments[1].clone()).unwrap();
        state.add_fragment(fragments[0].clone()).unwrap();
        assert_eq!(state.finalize().unwrap(), payload);
    }

    /// Regression: `add_fragment` read the reference identity back out of
    /// `self.fragments[&0]`, which panics when index 0 has not arrived. Frames
    /// arrive in any order, so a set that starts at index 1 is ordinary.
    #[test]
    fn reassembly_state_does_not_require_index_zero_first() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let mut state = ReassemblyState::new(fragments[3].clone(), 0);
        assert!(!state.add_fragment(fragments[2].clone()).unwrap());
        assert!(!state.add_fragment(fragments[1].clone()).unwrap());
        assert!(state.add_fragment(fragments[0].clone()).unwrap());
        assert_eq!(state.finalize().unwrap(), payload);
    }

    /// A foreign fragment must still be rejected when index 0 is absent.
    #[test]
    fn reassembly_state_rejects_a_foreign_fragment_without_index_zero() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);
        let foreign = split(&payload, [0xCD; 16], 300);

        let mut state = ReassemblyState::new(fragments[3].clone(), 0);
        assert!(matches!(
            state.add_fragment(foreign[1].clone()),
            Err(FragmentError::IntegrityMismatch { .. })
        ));
    }

    #[test]
    fn a_fragment_claiming_a_different_total_is_refused() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let mut state = ReassemblyState::new(fragments[0].clone(), 0);
        let mut wrong_total = fragments[1].clone();
        wrong_total.fragment_total = 9;
        assert!(matches!(
            state.add_fragment(wrong_total),
            Err(FragmentError::TotalMismatch {
                expected: 4,
                actual: 9
            })
        ));
    }

    #[test]
    fn an_index_beyond_the_total_is_refused() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let mut state = ReassemblyState::new(fragments[0].clone(), 0);
        let mut bad_index = fragments[1].clone();
        bad_index.fragment_index = 4;
        assert!(matches!(
            state.add_fragment(bad_index),
            Err(FragmentError::IndexOutOfRange { index: 4, total: 4 })
        ));
    }

    #[test]
    fn a_duplicate_fragment_does_not_complete_a_set_twice() {
        let payload = test_payload(600);
        let fragments = split(&payload, [0xAB; 16], 300);
        assert_eq!(fragments.len(), 2);

        let mut state = ReassemblyState::new(fragments[0].clone(), 0);
        assert!(!state.add_fragment(fragments[0].clone()).unwrap());
        assert!(state.add_fragment(fragments[1].clone()).unwrap());
        assert_eq!(state.finalize().unwrap(), payload);
    }

    #[test]
    fn reassembly_state_times_out() {
        let payload = test_payload(1000);
        let fragments = split(&payload, [0xAB; 16], 300);

        let state = ReassemblyState::new(fragments[0].clone(), 1000);
        assert!(!state.is_expired(4599, Duration::from_secs(3600)));
        assert!(state.is_expired(4601, Duration::from_secs(3600)));
    }
}
