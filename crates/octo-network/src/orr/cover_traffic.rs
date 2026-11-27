//! Cover traffic generation (RFC-0858 §6).
//!
//! **What cover traffic is, and what it is not.** A cover envelope is an
//! **ordinary envelope on a cover route** — a route instance whose
//! `route_nonce` is disjoint from the live route's, so its route id, its
//! keys, its counter and its replay namespace are all distinct from the live
//! route's (§6.1). The **cover rate** is a rate in messages per second, and
//! §6.2 defines the formula.
//!
//! **Cover traffic is NOT indistinguishable, and this RFC does not claim that
//! it is.** §6.3 says so in terms: there is no timing model, no jitter, no
//! scheduling discipline and no burst model; there is no size **distribution**
//! to match, only a length that matches when a cover envelope is emitted
//! against a live message; and §8's route selection is deterministic, so a
//! cover route built from the same DRS inputs as the live route may have the
//! **same hop set**, which is itself a distinguisher. §What This Protocol
//! Does Not Do, item 3, governs over §6.3.
//!
//! **The replay defence is the replay key and the high-water mark** (§10.2),
//! not a set of `(route_id, sequence)` pairs. This module's helper uses the
//! §10.2 replay key, which is bound to the route id, the message id **and**
//! the hop index.
//!
//! # RFC-0008 Execution Class Mapping (RFC-0858 §2)
//!
//! | Operation                    | Class |
//! |------------------------------|-------|
//! | Encryption/decryption        | B     |
//! | Onion verification           | A     |
//! | Cover traffic rate           | C     |
//! | Replay check                 | A     |
//! | Session key derivation       | A     |
//! | Hop MAC computation          | A     |
//! | Nonce construction           | A     |
//! | Route commitment             | A     |
//! | Transport selection          | B     |

use serde::{Deserialize, Serialize};

use crate::orr::session;

/// CoverPolicy — cover traffic generation policy (RFC-0858 §2.5).
///
/// The four variants are §2.5's, and §6.2's table maps each onto the two
/// knobs of the cover-rate formula: `Constant { min_rate }` sets
/// `MIN_COVER_RATE` and zeroes `COVER_RATIO`; `Proportional { ratio }` sets
/// `COVER_RATIO` and zeroes `MIN_COVER_RATE`; `Burst { sensitivity }` sets
/// both to zero, because §6.3 specifies no burst model and no detection
/// threshold; and `Disabled` emits nothing at all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub enum CoverPolicy {
    /// Constant rate: minimum envelopes per time period.
    ///
    /// The floor, in **messages per second**, is 0 to 1000000 inclusive — the
    /// range of the §Operational Requirements table.
    Constant {
        /// `MIN_COVER_RATE`: the floor in messages per second.
        min_rate: u32,
    },
    /// Proportional: cover traffic as a ratio of the source's own live message
    /// **rate** (not its volume — the quantity is a rate in messages per
    /// second), in **basis points**.
    ///
    /// 10000 = 1.0x. The field is a `u16`, so the representable range is 0 to
    /// 65535 inclusive ([`COVER_RATIO_FIELD_MAX`]). The largest value that
    /// still meets the cover overhead target is [`MAX_COVER_RATIO`] (4285),
    /// and a domain above it MUST record that it exceeds the target.
    Proportional {
        /// `COVER_RATIO`: the multiple of the live rate to cover, in basis
        /// points.
        ratio: u16,
    },
    /// Burst matching: cover traffic during detected bursts.
    ///
    /// §2.5 defines **no** behaviour for this variant, and §6.3 specifies no
    /// burst model and no detection threshold, so it produces **no** cover
    /// traffic in this revision and `sensitivity` carries **no defined
    /// meaning**. It is carried to §Future Work as F15; an implementation
    /// MUST NOT invent one.
    Burst {
        /// No defined meaning in this revision (F15).
        sensitivity: u8,
    },
    /// Disabled: no cover traffic (testing only).
    Disabled,
}

impl CoverPolicy {
    /// Whether the policy's values fall inside the ranges the §Operational
    /// Requirements table permits.
    ///
    /// The table gives `MIN_COVER_RATE` a range of 0 to 1000000 messages per
    /// second, and `COVER_RATIO` a range of 0 to 65535 basis points — the
    /// range of the `u16` that carries it, so the ratio's field cannot be out
    /// of range.
    pub fn validate(&self) -> Result<(), CoverPolicyError> {
        match self {
            CoverPolicy::Constant { min_rate } if *min_rate > MAX_MIN_COVER_RATE => {
                Err(CoverPolicyError::MinCoverRateOutOfRange {
                    min_rate: *min_rate,
                })
            }
            _ => Ok(()),
        }
    }

    /// Whether the policy's cover fraction of the **total** exceeds the 30%
    /// overhead target.
    ///
    /// §Operational Requirements: the target is a constraint on the domain's
    /// cover fraction of the total, "whichever variant sets it". For a
    /// `Proportional` domain the fraction is `r / (1 + r)` with
    /// `r = ratio / 10000`, so the target is met exactly when the ratio is at
    /// most [`MAX_COVER_RATIO`]. For a `Constant` domain the fraction is
    /// `min_rate / (live + min_rate)`, which the ratio condition does **not**
    /// bound at all.
    ///
    /// A domain that exceeds the target MUST record that it has, so this
    /// predicate is what a source reports.
    pub fn exceeds_overhead_target(&self, live_traffic_rate: u32) -> bool {
        match self {
            CoverPolicy::Proportional { ratio } => *ratio > MAX_COVER_RATIO,
            CoverPolicy::Constant { min_rate } => {
                // min / (live + min) > 0.30, computed without floats:
                // 10 * min > 3 * (live + min), i.e. 7 * min > 3 * live.
                (*min_rate as u64).saturating_mul(7) > (live_traffic_rate as u64).saturating_mul(3)
            }
            CoverPolicy::Burst { .. } | CoverPolicy::Disabled => false,
        }
    }
}

/// The label the cover payload's filler is keyed under.
///
/// §4.1's family table is **exhaustive** over the labelled derivations: every
/// derivation that carries a label uses a label from that table and no other,
/// and the table has no cover-payload row. The cover payload's bytes are
/// therefore **not** a labelled derivation at all: they are filler, and the
/// generator keys its XOF under the **cover domain key** — the family member
/// §4.1 does list — so no label outside the table is ever used.
///
/// The cover rate
///
/// The divisor that restores the unit of the proportional term.
///
/// `COVER_RATIO` is a basis-point quantity: 10000 = 1.0x. The division is by
/// integer division and the result is **rounded down** (floor), so a domain's
/// cover rate is never larger than the proportional term implies.
pub const COVER_RATIO_DIVISOR: u32 = 10_000;

/// The largest `COVER_RATIO` that still meets the cover overhead target.
///
/// §Operational Requirements: "`COVER_RATIO` MUST NOT exceed 4285 basis
/// points if the domain is to meet the overhead target", because cover over
/// live of `r` is a fraction `r / (1 + r)` of the total, and
/// `r / (1 + r) ≤ 0.30` is `r ≤ 3 / 7`, that is 4285 basis points.
///
/// A domain that needs more cover traffic than that is choosing to exceed
/// the target, and MUST record that it has — see
/// [`CoverPolicy::exceeds_overhead_target`].
pub const MAX_COVER_RATIO: u16 = 4_285;

/// The largest value the `u16` that carries `COVER_RATIO` can hold.
///
/// This is the **field's** range, not the target: the §Operational
/// Requirements table gives the field's range as 0 to 65535 basis points,
/// and the target's 4285 is [`MAX_COVER_RATIO`].
pub const COVER_RATIO_FIELD_MAX: u16 = u16::MAX;

/// The largest `MIN_COVER_RATE` the §Operational Requirements table permits.
pub const MAX_MIN_COVER_RATE: u32 = 1_000_000;

/// A cover policy that the RFC's configuration ranges do not permit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverPolicyError {
    /// `MIN_COVER_RATE` is above the §Operational Requirements table's range.
    MinCoverRateOutOfRange {
        /// The offending value.
        min_rate: u32,
    },
}

impl std::fmt::Display for CoverPolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoverPolicyError::MinCoverRateOutOfRange { min_rate } => write!(
                f,
                "MIN_COVER_RATE {min_rate} is outside the range 0 to {MAX_MIN_COVER_RATE}"
            ),
        }
    }
}

impl std::error::Error for CoverPolicyError {}

/// The cover rate for a domain, in messages per second (§6.2).
///
/// ```text
/// cover_rate = max(
///     MIN_COVER_RATE,
///     live_traffic_rate * COVER_RATIO / 10000
/// )
/// ```
///
/// `live_traffic_rate` is the source's **live** message rate **per second**,
/// measured over the preceding **60 seconds** — the rate window. The
/// proportional term is floored, and the floor is the domain's
/// `CoverPolicy::Constant { min_rate }`.
///
/// Which `CoverPolicy` variant selects which term is §6.2's table:
///
/// | `CoverPolicy` variant    | `MIN_COVER_RATE` | `COVER_RATIO` | Effect                        |
/// | ------------------------ | ---------------- | ------------- | ----------------------------- |
/// | `Constant { min_rate }`  | `min_rate`       | 0             | A fixed floor; the proportional term is ignored |
/// | `Proportional { ratio }` | 0                | `ratio`       | A multiple of the live rate, with no floor |
/// | `Burst { sensitivity }`  | 0                | 0             | **No cover traffic in this revision** (F15) |
/// | `Disabled`               | —                | —             | No cover traffic at all |
///
/// `Burst` has **no** defined behaviour: §6.3 specifies no burst model and
/// no detection threshold, and `sensitivity` carries no defined meaning
/// until §Future Work's F15 specifies it. A source MUST NOT invent one.
pub fn cover_rate(
    live_traffic_rate: u32,
    min_rate: u32,
    cover_ratio: u16,
) -> u32 {
    // The product is computed in 64 bits and the result is **saturated**,
    // not truncated: `live_traffic_rate * cover_ratio / 10000` can exceed
    // `u32::MAX` (a live rate of 1e9 with the largest ratio gives about
    // 6.5e9), and a truncating cast would wrap that into a small number — a
    // cover rate *below* the one the formula says, which is the wrong
    // direction to fail in.
    let proportional = (live_traffic_rate as u64 * cover_ratio as u64 / COVER_RATIO_DIVISOR as u64)
        .min(u32::MAX as u64) as u32;
    proportional.max(min_rate)
}

/// The cover rate a domain's policy selects, given its live message rate.
///
/// The `Burst` variant yields **zero**: this revision specifies no burst
/// model, so there is no burst traffic to emit.
pub fn cover_rate_for_policy(
    policy: &CoverPolicy,
    live_traffic_rate: u32,
) -> u32 {
    use CoverPolicy;
    match policy {
        CoverPolicy::Constant { min_rate } => cover_rate(live_traffic_rate, *min_rate, 0),
        CoverPolicy::Proportional { ratio } => cover_rate(live_traffic_rate, 0, *ratio),
        // No burst model exists in this revision (F15).
        CoverPolicy::Burst { .. } => 0,
        CoverPolicy::Disabled => 0,
    }
}

/// The cover payload's bytes: filler of exactly `size` bytes.
///
/// The output is **deterministic** given the same seed and size, which
/// makes it reproducible for testing and auditing. It is **not**
/// "computationally indistinguishable from live encrypted traffic" — there
/// is no such claim here, and §6.3 denies it: the cover envelope's
/// **structure** is what matches, not the statistical shape of its payload.
///
/// The XOF is keyed under the §4.1 family's cover label.
pub fn generate_cover_payload(size: usize, cover_domain_key: &[u8; 32]) -> Vec<u8> {
    let mut output = vec![0u8; size];
    let hasher = blake3::Hasher::new_keyed(cover_domain_key);
    let mut xof = hasher.finalize_xof();
    xof.fill(&mut output);
    output
}

/// The cover payload's length when it is emitted **against a live message**.
///
/// §6.3: the cover payload's length **MUST** equal the live payload's length,
/// so that the cover envelope's length — `320 + 370 x hop_count + payload` —
/// matches the live envelope's. A cover envelope of a different length would
/// be a size-analysis oracle.
///
/// Where the cover traffic is the **floor alone**, there is no live message
/// to match, and this RFC specifies **no** length rule: the cover envelope's
/// length is then a function of its own payload.
pub fn cover_payload_length_for(live_payload_len: usize) -> usize {
    live_payload_len
}

/// The §10.2 replay key for a `(route_id, message_id, hop_index)`.
///
/// This is the helper the replay defence uses: the defence is the **replay
/// key** plus the high-water mark (§10.2), not a set of `(route_id,
/// sequence)` pairs. The key binds the route id, the message id **and** the
/// hop index, so a message replayed at a different hop is a different key.
pub fn replay_key(route_id: &[u8; 32], message_id: &[u8; 32], hop_index: u16) -> [u8; 32] {
    session::replay_key(route_id, message_id, hop_index)
}

/// Whether a `(route_id, message_id, hop_index)` has already been seen.
///
/// The test is a membership test over the §10.2 replay key.
pub fn is_replay(
    route_id: &[u8; 32],
    message_id: &[u8; 32],
    hop_index: u16,
    seen: &std::collections::BTreeSet<[u8; 32]>,
) -> bool {
    seen.contains(&replay_key(route_id, message_id, hop_index))
}

/// The cover route's constraints against the live route's (§6.1, §6.3).
///
/// The two rules the RFC states about a cover route:
///
/// 1. The cover route's `hop_count` **MUST** equal the live route's, so that
///    the cover envelope's length is the same. A cover envelope of a
///    different length would be a size-analysis oracle.
/// 2. The cover route's `route_nonce` **MUST** be disjoint from the live
///    route's, so the cover route's route id — and with it its message id
///    namespace and its replay keys — is distinct. A source MUST NOT reuse a
///    live `route_nonce` for a cover route, and MUST NOT emit a cover
///    envelope on the live route's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoverRouteConstraints {
    /// The live route's hop count.
    pub live_hop_count: u16,
    /// The live route's route nonce.
    pub live_route_nonce: [u8; 32],
}

impl CoverRouteConstraints {
    /// Whether a candidate cover route satisfies both rules.
    pub fn admits(&self, cover_hop_count: u16, cover_route_nonce: &[u8; 32]) -> bool {
        cover_hop_count == self.live_hop_count && cover_route_nonce != &self.live_route_nonce
    }
}

/// RFC-0008 execution-class mapping for the ORR's operations.
///
/// The rows are the operations this module's tree implements, and their
/// classes are RFC-0858's §RFC-0008 Execution Class Mapping. Two of the
/// shipped rows were wrong and are corrected here:
///
/// - "Onion construction" is the layered **AEAD**, which §4.1 classes as
///   **Class B**. It is not route construction — route construction is route
///   **selection** (§8), which lives in RFC-0856's DRS and is not an
///   operation of this tree.
/// - "Cover traffic generation" is the cover **rate**, which is Class C.
///   The cover traffic's **timing** has no model in this RFC (§6.3), so
///   there is nothing further to classify.
pub const ORR_EXECUTION_CLASS_TABLE: &[(&str, &str)] = &[
    ("Encryption/decryption", "Class B"),
    ("Onion verification", "Class A"),
    ("Cover traffic rate", "Class C"),
    ("Replay check", "Class A"),
    ("Session key derivation", "Class A"),
    ("Hop MAC computation", "Class A"),
    ("Nonce construction", "Class A"),
    ("Route commitment", "Class A"),
    ("Transport selection", "Class B"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_payload_is_deterministic() {
        let seed = [0xAA; 32];
        let p1 = generate_cover_payload(256, &seed);
        let p2 = generate_cover_payload(256, &seed);
        assert_eq!(p1, p2);
        assert_eq!(p1.len(), 256);
    }

    #[test]
    fn a_different_seed_gives_a_different_payload() {
        let p1 = generate_cover_payload(256, &[0xAA; 32]);
        let p2 = generate_cover_payload(256, &[0xBB; 32]);
        assert_ne!(p1, p2);
    }

    #[test]
    fn the_cover_generator_uses_no_label_outside_the_family() {
        // The cover payload's filler is keyed under the cover domain key, so
        // the generator introduces no label of its own (§4.1's table is
        // exhaustive over the labelled derivations).
        assert!(
            session::LABEL_COVER_DOMAIN.starts_with("ocrypt:onion:v2:"),
            "the cover domain key's label MUST come from the §4.1 family"
        );
        assert!(
            !session::FORBIDDEN_DOMAINS.contains(&session::LABEL_COVER_DOMAIN),
            "the label MUST NOT be one of the forbidden domains"
        );
    }

    #[test]
    fn the_proportional_term_is_scaled_by_basis_points() {
        // 1.0x of a 10 messages/second live rate.
        assert_eq!(cover_rate(10, 0, 10_000), 10);
        // 1.5x.
        assert_eq!(cover_rate(10, 0, 15_000), 15);
        // 0.5x, floored.
        assert_eq!(cover_rate(10, 0, 5_000), 5);
        assert_eq!(cover_rate(3, 0, 5_000), 1);
    }

    #[test]
    fn the_floor_governs_when_it_is_higher() {
        assert_eq!(cover_rate(0, 7, 0), 7);
        assert_eq!(cover_rate(100, 7, 10_000), 100);
        // The floor wins only when the proportional term is lower.
        assert_eq!(cover_rate(1, 7, 0), 7);
    }

    #[test]
    fn the_burst_variant_emits_nothing() {
        let policy = CoverPolicy::Burst { sensitivity: 5 };
        assert_eq!(cover_rate_for_policy(&policy, 100), 0);
    }

    #[test]
    fn the_disabled_variant_emits_nothing() {
        let policy = CoverPolicy::Disabled;
        assert_eq!(cover_rate_for_policy(&policy, 100), 0);
    }

    #[test]
    fn the_cover_route_needs_the_same_hop_count_and_a_fresh_nonce() {
        let constraints = CoverRouteConstraints {
            live_hop_count: 3,
            live_route_nonce: [0x01; 32],
        };
        assert!(constraints.admits(3, &[0x02; 32]));
        // A different hop count is a length oracle.
        assert!(!constraints.admits(4, &[0x02; 32]));
        // Reusing the live nonce is a namespace collision.
        assert!(!constraints.admits(3, &[0x01; 32]));
    }

    #[test]
    fn the_replay_helper_uses_the_replay_key() {
        let mut seen = std::collections::BTreeSet::new();
        let route_id = [0x01; 32];
        let message_id = [0x02; 32];
        assert!(!is_replay(&route_id, &message_id, 0, &seen));
        seen.insert(replay_key(&route_id, &message_id, 0));
        assert!(is_replay(&route_id, &message_id, 0, &seen));
        // A different hop index is a different key.
        assert!(!is_replay(&route_id, &message_id, 1, &seen));
    }

    #[test]
    fn the_class_table_carries_the_corrected_rows() {
        let find = |name: &str| {
            ORR_EXECUTION_CLASS_TABLE
                .iter()
                .find(|(op, _)| *op == name)
                .map(|(_, class)| *class)
        };
        assert_eq!(find("Encryption/decryption"), Some("Class B"));
        assert_eq!(find("Cover traffic rate"), Some("Class C"));
        assert_eq!(find("Replay check"), Some("Class A"));
        assert_eq!(find("Session key derivation"), Some("Class A"));
        assert_eq!(find("Hop MAC computation"), Some("Class A"));
        assert!(
            find("Onion construction").is_none(),
            "the shipped row named the AEAD, which this RFC calls encryption/decryption"
        );
    }

    /// The proportional term is computed in 64 bits and **saturated**, never
    /// truncated: a truncating cast would turn an over-large cover rate into
    /// a rate *below* the one the formula says.
    #[test]
    fn the_proportional_term_saturates_instead_of_truncating() {
        // 65535 basis points of a 1e9 messages/second live rate is about
        // 6.55e9 messages/second, which does not fit in a u32.
        assert_eq!(
            cover_rate(1_000_000_000, 0, COVER_RATIO_FIELD_MAX),
            u32::MAX
        );
        // A rate that fits is exact.
        assert_eq!(cover_rate(1_000_000, 0, 10_000), 1_000_000);
    }

    /// `MIN_COVER_RATE`'s range is the §Operational Requirements table's, and
    /// the policy is validated against it.
    #[test]
    fn the_min_cover_rate_range_is_enforced() {
        let ok = CoverPolicy::Constant {
            min_rate: MAX_MIN_COVER_RATE,
        };
        assert!(ok.validate().is_ok());
        let too_high = CoverPolicy::Constant {
            min_rate: MAX_MIN_COVER_RATE + 1,
        };
        assert_eq!(
            too_high.validate(),
            Err(CoverPolicyError::MinCoverRateOutOfRange {
                min_rate: MAX_MIN_COVER_RATE + 1,
            })
        );
        // The other variants carry no out-of-range value.
        assert!(CoverPolicy::Proportional { ratio: 0 }.validate().is_ok());
        assert!(CoverPolicy::Burst { sensitivity: 9 }.validate().is_ok());
        assert!(CoverPolicy::Disabled.validate().is_ok());
    }

    /// The overhead target's 4285 basis points is the largest ratio that
    /// still keeps the cover fraction of the total at or below 30%.
    #[test]
    fn the_overhead_target_is_the_rfc_s_cap() {
        assert_eq!(MAX_COVER_RATIO, 4_285);
        let at_target = CoverPolicy::Proportional {
            ratio: MAX_COVER_RATIO,
        };
        assert!(!at_target.exceeds_overhead_target(0));
        let over_target = CoverPolicy::Proportional {
            ratio: MAX_COVER_RATIO + 1,
        };
        assert!(over_target.exceeds_overhead_target(0));
    }

    /// A `Constant` domain's overhead is set by its floor, and the ratio
    /// condition does not bound it: the fraction is `min / (live + min)`.
    #[test]
    fn the_constant_variant_reports_its_own_overhead() {
        // 3 messages/second of cover against 10 live is 23% of the total.
        let under = CoverPolicy::Constant { min_rate: 3 };
        assert!(!under.exceeds_overhead_target(10));
        // 5 against 10 is 33% of the total, which is over the target.
        let over = CoverPolicy::Constant { min_rate: 5 };
        assert!(over.exceeds_overhead_target(10));
        // An idle source emits cover at 100% of its envelopes.
        let idle = CoverPolicy::Constant { min_rate: 1 };
        assert!(idle.exceeds_overhead_target(0));
        // The variants that emit nothing never exceed the target.
        assert!(!CoverPolicy::Burst { sensitivity: 3 }.exceeds_overhead_target(0));
        assert!(!CoverPolicy::Disabled.exceeds_overhead_target(0));
    }
}
