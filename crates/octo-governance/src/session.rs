//! Layer B `GovernanceSession` substrate (RFC-0011-g §7.4
//! stateless caller-owned state container).
//!
//! ## Why a session object?
//!
//! RFC-0011-g §7.4 declares the substrate functions (`snapshot`,
//! `attest`, `vote`) as stateless signatures — the function
//! arguments carry only the per-call inputs, no log / registry /
//! clock references. The state those functions consult (the
//! append-only ledgers, the capability registry, the operator's
//! active DID, the substrate clock) lives in a **caller-owned**
//! `GovernanceSession` object that the substrate reads by
//! reference. This preserves the RFC §7.4 contract while moving
//! the substrate from "global statics" to "dependency
//! injection" — the same pattern the CLI already uses to thread
//! the `WalletSignerAdapter` through the capability signer
//! surface (RFC-0015-a §6.5 paired-acceptance bridge).
//!
//! ## Layer discipline
//!
//! This module is **Layer B (RFC-driven additive only)**. It
//! owns no IO, no randomness, no storage; the canonical
//! [`WallClock`](octo_time::wall::WallClock) is the only abstraction over
//! time. The substrate uses `Arc<dyn WallClock>` so the CLI can swap in a
//! `SystemClock` in production and a `ManualClock` in tests / audit replays
//! without touching the substrate callers. This crate used to declare its own
//! seconds-based `Clock`; it now consumes the canonical millisecond one and
//! converts at [`GovernanceSession::now_unix`], which is where the seconds
//! wire shape belongs.
//!
//! ## Caller-owned
//!
//! The `GovernanceSession` is constructed once per CLI invocation
//! and held by the CLI dispatch layer; the substrate functions
//! borrow `&GovernanceSession` and never own one. This keeps the
//! "stateless substrate" promise intact: every substrate call is
//! pure w.r.t. its arguments + the session the caller provided.

use std::sync::Arc;

use octo_governance_core::GovernanceError;
use octo_time::wall::WallClock;

use crate::attest::AttestationLog;
use crate::vote::{CapabilityRegistry, VoteLog};

/// Caller-owned governance substrate state container. Holds
/// the append-only ledgers, the capability registry, the
/// substrate clock, and the operator's active DID.
///
/// ## Construction
///
/// ```ignore
/// let session = GovernanceSession::new(
///     "did:octo:z6MkAlice...",
///     Arc::new(SystemClock),
/// );
/// session.register_capability("cap-001", Arc::new(my_signer));
/// ```
///
/// The CLI constructs one session per invocation and threads
/// `&session` through every substrate call. The substrate
/// functions (`vote_v2`, `attest_v2`, future `snapshot_v2`)
/// accept `&GovernanceSession` as the implicit-state carrier.
pub struct GovernanceSession {
    /// Append-only vote ledger. `vote_v2` consults + extends.
    vote_log: VoteLog,
    /// Append-only attestation ledger. `attest_v2` consults + extends.
    attestation_log: AttestationLog,
    /// Capability registry mapping `voter_cap_id → Arc<dyn
    /// EnvelopeSigner>`. The CLI populates this at session
    /// construction from the wallet's capability set.
    capability_registry: CapabilityRegistry,
    /// Substrate clock (deterministic for tests via `ManualClock`,
    /// system clock in production via `SystemClock`).
    clock: Arc<dyn WallClock>,
    /// Operator's active local DID. Surfaced to substrate
    /// functions for prereq gates + audit ledger stamps.
    active_did: String,
}

impl GovernanceSession {
    /// Construct a fresh session. `active_did` is the operator's
    /// local DID; `clock` is the substrate clock abstraction.
    #[must_use]
    pub fn new(active_did: impl Into<String>, clock: Arc<dyn WallClock>) -> Self {
        Self {
            vote_log: VoteLog::new(),
            attestation_log: AttestationLog::new(),
            capability_registry: CapabilityRegistry::new(),
            clock,
            active_did: active_did.into(),
        }
    }

    /// Register a capability under the given `voter_cap_id`.
    /// Last-writer-wins on duplicate registrations. Mirrors the
    /// `CapabilityRegistry::register` surface so the CLI can
    /// populate the registry at session construction time.
    /// Fail-closed on mutex poisoning via `GovernanceError::Internal`.
    pub fn register_capability(
        &self,
        voter_cap_id: impl Into<String>,
        signer: Arc<dyn crate::attest::EnvelopeSigner>,
    ) -> Result<(), GovernanceError> {
        self.capability_registry
            .register(voter_cap_id.into(), signer)
    }

    /// Borrow the append-only vote ledger (read-only inspection).
    #[must_use]
    pub fn vote_log(&self) -> &VoteLog {
        &self.vote_log
    }

    /// Borrow the append-only attestation ledger (read-only inspection).
    #[must_use]
    pub fn attestation_log(&self) -> &AttestationLog {
        &self.attestation_log
    }

    /// Borrow the capability registry (read-only inspection).
    #[must_use]
    pub fn capability_registry(&self) -> &CapabilityRegistry {
        &self.capability_registry
    }

    /// Operator's active local DID (read-only).
    #[must_use]
    pub fn active_did(&self) -> &str {
        &self.active_did
    }

    /// Read the substrate clock **in unix seconds**.
    ///
    /// The canonical [`WallClock`] speaks milliseconds; this substrate's
    /// receipt fields (`recorded_at_unix`, `appended_at_unix`) are seconds on
    /// the wire, and that wire shape is what the conversion preserves. The
    /// truncation is deliberate and lossy: a receipt minted twice inside one
    /// second carries the same stamp, which is what the seconds field has
    /// always meant here.
    #[must_use]
    pub fn now_unix(&self) -> u64 {
        self.clock.unix_millis() / 1_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_time::wall::{ManualClock, SystemClock};

    #[test]
    fn manual_clock_starts_at_seed_value() {
        let clk = ManualClock::new(1_700_000_000_000);
        assert_eq!(clk.unix_millis(), 1_700_000_000_000);
    }

    #[test]
    fn manual_clock_set_advances_value() {
        let clk = ManualClock::new(1_700_000_000_000);
        clk.set(1_700_000_500_000);
        assert_eq!(clk.unix_millis(), 1_700_000_500_000);
    }

    #[test]
    fn system_clock_returns_nonzero() {
        // Smoke test: SystemClock must return a sane unix
        // timestamp (well past the year 2000 = 946_684_800).
        let now = SystemClock.unix_millis() / 1_000;
        assert!(
            now > 946_684_800,
            "SystemClock returned pre-2000 timestamp: {now}"
        );
    }

    #[test]
    fn a_session_reports_seconds_not_milliseconds() {
        // The canonical clock speaks milliseconds and this substrate's wire
        // fields are seconds. Without the conversion a receipt would carry a
        // stamp a thousand times too large.
        let session = GovernanceSession::new(
            "did:octo:test",
            Arc::new(ManualClock::new(1_700_000_000_999)),
        );
        assert_eq!(session.now_unix(), 1_700_000_000);
    }

    #[test]
    fn governance_session_new_carries_state() {
        let session = GovernanceSession::new("did:octo:test", Arc::new(SystemClock));
        assert_eq!(session.active_did(), "did:octo:test");
        assert_eq!(session.vote_log().proposal_count().expect("unpoisoned"), 0);
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 0);
        assert_eq!(session.capability_registry().len().expect("unpoisoned"), 0);
        assert!(session.now_unix() > 0);
    }

    #[test]
    fn governance_session_register_capability_populates_registry() {
        use crate::attest::EnvelopeSigner;

        struct DummySigner;
        impl EnvelopeSigner for DummySigner {
            fn sign_envelope(&self, _: &[u8]) -> Result<[u8; 64], String> {
                Ok([0u8; 64])
            }

            fn did(&self) -> String {
                "did:octo:test".to_string()
            }
        }

        let session = GovernanceSession::new("did:octo:test", Arc::new(ManualClock::new(0)));
        assert_eq!(session.capability_registry().len().expect("unpoisoned"), 0);
        session
            .register_capability("cap-001", Arc::new(DummySigner))
            .expect("register unpoisoned");
        assert_eq!(session.capability_registry().len().expect("unpoisoned"), 1);
    }

    #[test]
    fn governance_session_with_fixed_clock_is_deterministic() {
        let session = GovernanceSession::new(
            "did:octo:test",
            Arc::new(ManualClock::new(1_700_000_000_000)),
        );
        assert_eq!(session.now_unix(), 1_700_000_000);
    }
}
