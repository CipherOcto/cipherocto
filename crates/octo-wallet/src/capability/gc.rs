// RFC-0957-A1 §Future Work F2 — Catalog GC.
//
// Sweep Revoked/Expired rows older than the configured retention window
// (default: 30 days). The sweep is policy-based and configurable via
// `HolderRegistry::set_retention_days(u32)` (deferred trait extension;
// this mission ships the policy struct + standalone sweep function).
//
// GC invariants (as amended by RFC-0977 Amendment 1):
//   - A **revoked** capability is NEVER swept. The revocation is a row in
//     the registry's `revocation_events` table and it has no lifecycle
//     (RFC-0977 Rule L1): a revocation that disappears is a capability that
//     revives. The sweep's input therefore excludes revoked capabilities, and
//     the candidate says so.
//   - An **expired** capability (`ttl_millis_unix < now`) is swept once it is
//     older than the retention window: `ttl_millis_unix + retention_millis`.
//   - Perpetual records (`ttl_millis_unix == 0`) are NEVER swept (they have no
//     expiry).
//
// Scope of this mission:
//   - `GcPolicy` struct (retention_days + max_sweep_count)
//   - `sweep_eligible` predicate (pure function, easy to unit test)
//   - `GcReport` summary (swept_count, preserved_count)
//   - TV F2: 31-day-old revoked record → swept; 29-day-old → preserved
//
// Out of mission scope:
//   - The `HolderRegistry::set_retention_days` trait extension (deferred to
//     a follow-up to avoid wire-breaking changes; sweeps are policy-driven
//     for now)
//   - Storage adapter implementation (mission 0862 substrate)

/// Default retention window: 30 days (RFC-0957-A1 §F2).
pub const DEFAULT_RETENTION_DAYS: u32 = 30;

/// Maximum records swept per sweep call (bounded to prevent OOM on large
/// registries). Operators can re-run if exceeded.
pub const DEFAULT_MAX_SWEEP_COUNT: usize = 10_000;

/// GC policy — retention + sweep bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GcPolicy {
    /// Retention in days; rows older than this AND eligible are swept.
    pub retention_days: u32,
    /// Maximum rows swept per call.
    pub max_sweep_count: usize,
}

impl Default for GcPolicy {
    fn default() -> Self {
        Self {
            retention_days: DEFAULT_RETENTION_DAYS,
            max_sweep_count: DEFAULT_MAX_SWEEP_COUNT,
        }
    }
}

/// Minimal projection of a `HolderRecord` for GC decisions. The full
/// `HolderRecord` lives in `quota-router-storage` (mission 0957-c); we
/// extract the GC-relevant fields to avoid the dep inversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GcCandidate {
    pub cap_root_hash: [u8; 32],
    /// `ttl_millis_unix` — 0 means perpetual (never swept on TTL).
    pub ttl_millis_unix: u64,
    /// Whether a **revocation event** exists for this capability.
    ///
    /// The revocation is not a field on the holder record; it is a row in the
    /// registry's `revocation_events` table (RFC-0977 Amendment 1). The
    /// sweep reads that table and carries the answer here.
    ///
    /// A revoked capability is **never** swept: the revocation is terminal
    /// (RFC-0977 Rule L1).
    pub revoked: bool,
}

/// Result of a GC sweep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GcReport {
    /// Number of records swept.
    pub swept_count: usize,
    /// Number of records preserved (eligible but within retention window).
    pub preserved_count: usize,
    /// Number of records skipped because they're perpetual.
    pub skipped_perpetual_count: usize,
}

/// Convert retention_days to milliseconds.
fn retention_millis(policy: &GcPolicy) -> u64 {
    u64::from(policy.retention_days).saturating_mul(86_400_000)
}

/// Determine whether a `GcCandidate` is eligible for sweep under the given
/// policy at `now_millis_unix`.
///
/// Returns `true` iff the candidate is **expired** and older than the
/// retention window.
///
/// A **revoked** capability is never eligible: the revocation is terminal
/// (RFC-0977 Rule L1), and a swept revocation is a revocation that
/// disappears.
pub fn sweep_eligible(candidate: &GcCandidate, policy: &GcPolicy, now_millis_unix: u64) -> bool {
    let ret_ms = retention_millis(policy);

    // A revocation is terminal. The row stays.
    if candidate.revoked {
        return false;
    }

    // Perpetual records are NEVER swept.
    if candidate.ttl_millis_unix == 0 {
        return false;
    }

    // Expired (non-perpetual) records: check retention window since expiry.
    if now_millis_unix >= candidate.ttl_millis_unix {
        let expired_at = candidate.ttl_millis_unix;
        return now_millis_unix.saturating_sub(expired_at) >= ret_ms;
    }

    false
}

/// Sweep a slice of candidates, returning a `GcReport` and the indices of
/// the swept records.
///
/// The caller is responsible for actually removing the records from the
/// registry; this function is a pure decision oracle.
pub fn sweep_candidates(
    candidates: &[GcCandidate],
    policy: &GcPolicy,
    now_millis_unix: u64,
) -> (GcReport, Vec<usize>) {
    let mut swept_indices = Vec::new();
    let mut swept_count = 0;
    let mut preserved_count = 0;
    let mut skipped_perpetual_count = 0;

    for (idx, c) in candidates.iter().enumerate() {
        if c.revoked {
            // A revocation is terminal: the row is preserved, and the sweep
            // says so rather than counting it as swept (RFC-0977 Rule L1).
            preserved_count += 1;
            continue;
        }
        if c.ttl_millis_unix == 0 {
            skipped_perpetual_count += 1;
            continue;
        }
        if sweep_eligible(c, policy, now_millis_unix) {
            if swept_count < policy.max_sweep_count {
                swept_indices.push(idx);
                swept_count += 1;
            }
        } else {
            preserved_count += 1;
        }
    }

    (
        GcReport {
            swept_count,
            preserved_count,
            skipped_perpetual_count,
        },
        swept_indices,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A candidate that expired `expired_ago` milliseconds ago.
    fn expired(expired_ago: u64) -> GcCandidate {
        let now = 1_700_000_000_000;
        GcCandidate {
            cap_root_hash: [0x33; 32],
            ttl_millis_unix: now - expired_ago,
            revoked: false,
        }
    }

    /// TV F2: a capability that expired 31 days ago is eligible for sweep.
    #[test]
    fn expired_31_days_old_is_eligible() {
        let now = 1_700_000_000_000;
        let c = expired(31 * 86_400_000);
        assert!(sweep_eligible(&c, &GcPolicy::default(), now));
    }

    /// TV F2: a capability that expired 29 days ago is preserved.
    #[test]
    fn expired_29_days_old_is_preserved() {
        let now = 1_700_000_000_000;
        let c = expired(29 * 86_400_000);
        assert!(!sweep_eligible(&c, &GcPolicy::default(), now));
    }

    /// A **revoked** capability is never swept, however old it is
    /// (RFC-0977 Rule L1): the revocation is terminal, and a swept
    /// revocation is a revocation that disappears.
    #[test]
    fn a_revoked_capability_is_never_swept() {
        let now = 1_700_000_000_000;
        let mut c = expired(365 * 86_400_000);
        c.revoked = true;
        assert!(!sweep_eligible(&c, &GcPolicy::default(), now));

        let (report, indices) = sweep_candidates(&[c], &GcPolicy::default(), now);
        assert_eq!(report.swept_count, 0, "a revoked row must not be swept");
        assert_eq!(report.preserved_count, 1);
        assert!(indices.is_empty());
    }

    #[test]
    fn perpetual_record_never_swept() {
        let c = GcCandidate {
            cap_root_hash: [0x11; 32],
            ttl_millis_unix: 0,
            revoked: false,
        };
        assert!(!sweep_eligible(&c, &GcPolicy::default(), u64::MAX));
    }

    #[test]
    fn expired_record_swept_after_retention() {
        let policy = GcPolicy::default();
        let now = 1_700_000_000_000;
        let c = GcCandidate {
            cap_root_hash: [0x22; 32],
            ttl_millis_unix: now - 31 * 86_400_000, // expired 31d ago
            revoked: false,
        };
        assert!(sweep_eligible(&c, &policy, now));
    }

    #[test]
    fn sweep_candidates_respects_max_count() {
        let policy = GcPolicy {
            retention_days: 1,
            max_sweep_count: 5,
        };
        let now = 1_700_000_000_000;
        let mut candidates = Vec::new();
        for i in 0..5u8 {
            candidates.push(expired(2 * 86_400_000));
            candidates.last_mut().unwrap().cap_root_hash = [i; 32];
        }
        let (report, indices) = sweep_candidates(&candidates, &policy, now);
        assert_eq!(report.swept_count, 5);
        assert_eq!(report.preserved_count, 0);
        assert_eq!(indices.len(), 5);
    }

    #[test]
    fn sweep_candidates_caps_overflow() {
        // 10 candidates, max_sweep_count = 5 → 5 swept + 5 unaccounted (overflow).
        let policy = GcPolicy {
            retention_days: 1,
            max_sweep_count: 5,
        };
        let now = 1_700_000_000_000;
        let mut candidates = Vec::new();
        for i in 0..10u8 {
            candidates.push(expired(2 * 86_400_000));
            candidates.last_mut().unwrap().cap_root_hash = [i; 32];
        }
        let (report, _indices) = sweep_candidates(&candidates, &policy, now);
        // Sweep budget exhausted at 5; remaining 5 are NOT preserved (they
        // were eligible). Operators must re-run.
        assert_eq!(report.swept_count, 5);
        assert_eq!(report.preserved_count, 0);
    }

    #[test]
    fn custom_retention_days() {
        let policy = GcPolicy {
            retention_days: 7,
            max_sweep_count: 100,
        };
        let now = 1_700_000_000_000;
        // 8 days old → eligible under 7-day policy.
        let c = expired(8 * 86_400_000);
        assert!(sweep_eligible(&c, &policy, now));
        // 6 days old → preserved under 7-day policy.
        let c = expired(6 * 86_400_000);
        assert!(!sweep_eligible(&c, &policy, now));
    }

    #[test]
    fn default_policy_is_30_days() {
        assert_eq!(GcPolicy::default().retention_days, DEFAULT_RETENTION_DAYS);
        assert_eq!(DEFAULT_RETENTION_DAYS, 30);
    }
}
