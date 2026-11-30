//! `SpendLedger` trait + `InMemorySpendLedger` impl (RFC-0862 atomic
//! transaction substrate for paid-query drain).
//!
//! ## Layer E (per-extension)
//!
//! This module sits at Layer E per `docs/architecture/design-principles.md`.
//! The trait defines the **drain primitive** that downstream consumers
//! (the wallet-node `WALLET_PAID_QUERY_VERIFY` handler) call after a
//! `Proceed` decision. The default backend is in-memory; production
//! deployments inject a Stoolap-backed ledger via `Arc<dyn SpendLedger>`.
//!
//! ## Why a separate trait (not extending `HolderRegistry`)?
//!
//! `HolderRegistry` (Layer A substrate) owns `HolderRecord`-shaped
//! capability metadata per RFC-0957-A1 §Algorithms. Per
//! `docs/architecture/design-principles.md` ("no parallel abstractions" +
//! "single responsibility"), the spend ledger is a separate concern
//! from capability storage — different storage layout, different
//! consistency model (drain is atomic-per-(holder, macaroon); lookup
//! is content-addressable). Splitting the two lets each substrate
//! evolve at its own cadence.
//!
//! ## The holder is authenticated, never spelled (RFC-0975 Rule P1)
//!
//! Every method of this trait takes an
//! [`octo_ident::AuthenticatedIdentity`] — **not** a DID string. The
//! row's key is the row's primary key, so two spellings of one holder
//! are two rows and two balances (RFC-0873 Rule F9), and a trait that
//! took a string would leave the choice of spelling to its caller.
//!
//! An `AuthenticatedIdentity` cannot be forged: it is only produced by a
//! verification that succeeded. The holder's identity is **derived** from
//! the key the request carried (RFC-0976 B1), and the holder's proof of
//! possession is **verified** before it reaches this trait (RFC-0976 B3).
//! The trait's job is to file the row under the derived DID and to
//! charge that same row — and it cannot do either for a holder it was
//! not given.
//!
//! The **write path** ([`SpendLedger::seed`]) and the **drain path**
//! ([`SpendLedger::try_deduct`]) both take that identity, and they are
//! named separately because the drain is a read-modify-write: it decides
//! which row is **charged**. A change that covered only the write path
//! would leave the money moving by spelling.
//!
//! ## Atomicity guarantee
//!
//! `try_deduct` is atomic with respect to the (holder_did,
//! macaroon_id) key: either the full `cost` is deducted AND the
//! remaining balance returned, or the balance is unchanged AND a
//! `SpendLedgerError` is returned. Concurrent calls serialize on the
//! per-key lock so a concurrent drain cannot double-spend.
//!
//! ## Adversary closures
//!
//! - **A7 (arithmetic overflow):** cost and balance use `u128` —
//!   overflow impossible at worst-case scale.
//! - **A10 (post-expiry queries):** wallet handler refuses to drain
//!   after `caveat.expires_at_unix_ms`; this trait only enforces
//!   the balance gate (expiry is upstream in `verify_paid_query`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use octo_cap_macaroon::MacaroonId;
use octo_determin::{dqa_cmp, dqa_sub};
use octo_ident::{AuthenticatedIdentity, IdentityError, WireDid};

use crate::holder::LedgerHolder;
use crate::{Dqa, PaidQueryError};

/// Spend-ledger backend trait.
///
/// Implementations MUST guarantee atomicity per
/// `(holder_did, macaroon_id)` key (see module docs).
///
/// Every method takes the holder as an **authenticated identity**: the
/// row's key is derived from a key the holder proved it holds, never
/// from a string the caller supplied.
pub trait SpendLedger: Send + Sync + std::fmt::Debug {
    /// Seed the balance for a `(holder_did, macaroon_id)` pair. Called
    /// by the wallet at mint time when a `PaymentCaveat` is attached
    /// to a capability.
    ///
    /// The row is filed under `holder.did()` — the **derived** canonical
    /// DID — so the row's key cannot be a spelling.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage
    /// failure.
    fn seed(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
        budget: Dqa,
    ) -> Result<(), SpendLedgerError>;

    /// Atomically deduct `cost` from the `(holder_did, macaroon_id)`
    /// balance. Returns the new remaining balance on success.
    ///
    /// # Errors
    /// - `SpendLedgerError::UnknownHolder` if no balance record exists
    ///   for the `(holder_did, macaroon_id)` pair.
    /// - `SpendLedgerError::InsufficientBalance` if balance < cost.
    /// - `SpendLedgerError::Storage` on underlying storage failure.
    fn try_deduct(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
        cost: Dqa,
    ) -> Result<Dqa, SpendLedgerError>;

    /// Read-only balance lookup. Returns `None` if no record exists.
    ///
    /// # Errors
    /// Returns `SpendLedgerError::Storage` on underlying storage
    /// failure.
    fn balance(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
    ) -> Result<Option<Dqa>, SpendLedgerError>;
}

/// Authenticate a holder for a ledger call, in the ledger's own
/// taxonomy.
///
/// This is the step that stands between a request and the ledger: the
/// holder's identity is **derived** from the key the request carried
/// (RFC-0976 B1) and the holder's proof of possession is **verified**
/// (RFC-0976 B3), and the two refusals RFC-0975 names keep their own
/// names — a request that carries no key is
/// [`SpendLedgerError::NoKeySupplied`] and a proof that does not verify
/// is [`SpendLedgerError::ProofInvalid`].
///
/// Neither is an unknown holder. A holder that cannot be derived is a
/// different failure from a holder with no balance, and a mapping that
/// turns every failure into a lookup miss hides the attack behind a
/// miss (RFC-0975 §Error Handling).
///
/// # Errors
/// - `SpendLedgerError::NoKeySupplied` when the request carries no key.
/// - `SpendLedgerError::ProofInvalid` when the holder's proof does not
///   verify.
/// - `SpendLedgerError::Identity` for any other identity failure.
pub fn authenticate_holder(
    holder: &LedgerHolder,
) -> Result<AuthenticatedIdentity, SpendLedgerError> {
    holder.authenticate().map_err(SpendLedgerError::from)
}

/// Spend-ledger errors (trait-impl-shared; `PaidQueryError` re-exports
/// the per-call-site variants).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpendLedgerError {
    /// No balance record exists for the `(holder_did, macaroon_id)`
    /// pair. The wallet must `seed` before draining.
    #[error("no balance record for holder/macaroon; wallet must seed before deduct")]
    UnknownHolder,
    /// Balance < proposed cost. Carries both numbers for caller
    /// diagnostics.
    #[error("insufficient balance: balance={balance:?}, cost={cost:?}")]
    InsufficientBalance {
        /// Current balance (Dqa).
        balance: Dqa,
        /// Proposed cost (Dqa).
        cost: Dqa,
    },
    /// The request carried **no key**, so no holder could be derived.
    ///
    /// RFC-0975 §Error Handling names this refusal
    /// (`IdentityError::NoKeySupplied`). It is **not** an unknown holder:
    /// the two are different failures, and a ledger that reported a
    /// missing key as a missing balance would hide the absence behind a
    /// lookup miss.
    #[error("no key supplied: the request carries no holder key")]
    NoKeySupplied,
    /// The holder's proof did not verify.
    ///
    /// RFC-0975 §Error Handling names this refusal
    /// (`SpendLedgerError::ProofInvalid`). It MUST NOT be reported as an
    /// unknown holder: a mapping that turns every failure into a lookup
    /// miss hides the attack behind a miss.
    #[error("the holder's proof did not verify")]
    ProofInvalid,
    /// Another identity failure: an algorithm this process does not
    /// implement, or a purpose that is not registered.
    ///
    /// Distinct from a failed verification, and distinct from a missing
    /// key. The registry's own reasoning applies — "this deployment
    /// supports nothing yet" and "this identifier names an algorithm I do
    /// not implement" are different facts.
    #[error("identity error: {0}")]
    Identity(#[source] IdentityError),
    /// Underlying storage failure (e.g. Stoolap transaction error).
    #[error("spend-ledger storage error: {0}")]
    Storage(String),
}

impl From<IdentityError> for SpendLedgerError {
    /// Map an identity failure onto the ledger's taxonomy.
    ///
    /// The two refusals RFC-0975 names keep their own names — a missing
    /// key and a proof that did not verify are **not** an unknown holder
    /// — and every other identity failure keeps its own identity error
    /// rather than being flattened into one of them.
    fn from(e: IdentityError) -> Self {
        match e {
            IdentityError::NoKeySupplied => Self::NoKeySupplied,
            IdentityError::ProofInvalid => Self::ProofInvalid,
            other => Self::Identity(other),
        }
    }
}

impl From<SpendLedgerError> for PaidQueryError {
    fn from(e: SpendLedgerError) -> Self {
        match e {
            SpendLedgerError::UnknownHolder => PaidQueryError::UnknownHolder,
            SpendLedgerError::InsufficientBalance { balance, cost } => {
                PaidQueryError::InsufficientBalance { balance, cost }
            }
            // The two refusals keep their names. A proof that did not
            // verify is not a missing balance, and reporting it as one
            // hides the attack behind a lookup miss (RFC-0975
            // §Error Handling).
            SpendLedgerError::NoKeySupplied => PaidQueryError::NoKeySupplied,
            SpendLedgerError::ProofInvalid => PaidQueryError::ProofInvalid,
            SpendLedgerError::Identity(e) => PaidQueryError::Identity(e.to_string()),
            // A storage failure is a storage failure. It used to be
            // flattened into `UnknownHolder`, which told the caller the
            // holder was unknown when the truth was that the ledger could
            // not be read.
            SpendLedgerError::Storage(e) => PaidQueryError::Storage(e),
        }
    }
}

/// In-memory `SpendLedger` implementation. Default backend for tests
/// + single-process deployments.
#[derive(Clone, Debug, Default)]
pub struct InMemorySpendLedger {
    inner: Arc<Mutex<LedgerState>>,
}

#[derive(Debug, Default)]
struct LedgerState {
    per_holder: HashMap<(WireDid, MacaroonId), Dqa>,
}

impl InMemorySpendLedger {
    /// Construct an empty in-memory ledger.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LedgerState::default())),
        }
    }
}

impl SpendLedger for InMemorySpendLedger {
    fn seed(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
        budget: Dqa,
    ) -> Result<(), SpendLedgerError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| SpendLedgerError::Storage("ledger mutex poisoned".to_owned()))?;
        state
            .per_holder
            .insert((holder.did().clone(), *macaroon_id), budget);
        Ok(())
    }

    fn try_deduct(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
        cost: Dqa,
    ) -> Result<Dqa, SpendLedgerError> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| SpendLedgerError::Storage("ledger mutex poisoned".to_owned()))?;
        let key = (holder.did().clone(), *macaroon_id);
        let balance = state
            .per_holder
            .get_mut(&key)
            .ok_or(SpendLedgerError::UnknownHolder)?;
        if dqa_cmp(*balance, cost) < 0 {
            return Err(SpendLedgerError::InsufficientBalance {
                balance: *balance,
                cost,
            });
        }
        // NOTE: the "guarded by dqa_cmp >= 0" justification below is
        // NOT unconditional. `dqa_cmp` canonicalizes both operands, but
        // `dqa_sub` feeds raw operands to `align_scales`, and `Dqa::new`
        // does not canonicalize. So a non-canonical operand can make
        // `dqa_cmp >= 0` true while `dqa_sub` returns Overflow, and this
        // expect then panics. Measured end to end through the drain.
        // See mission `dqa-cmp-and-dqa-sub-disagree-on-canonicalization`.
        *balance = dqa_sub(*balance, cost).expect("guarded by dqa_cmp >= 0");
        Ok(*balance)
    }

    fn balance(
        &self,
        holder: &AuthenticatedIdentity,
        macaroon_id: &MacaroonId,
    ) -> Result<Option<Dqa>, SpendLedgerError> {
        let state = self
            .inner
            .lock()
            .map_err(|_| SpendLedgerError::Storage("ledger mutex poisoned".to_owned()))?;
        Ok(state
            .per_holder
            .get(&(holder.did().clone(), *macaroon_id))
            .copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::holder::{paid_query_purpose, PAID_QUERY_REQUEST_DOMAIN};
    use octo_ident::ProofContext;

    fn sample_macaroon_id() -> MacaroonId {
        let mut id = [0u8; 16];
        for (i, b) in id.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(1);
        }
        id
    }

    /// Test helper: build a `Dqa` at `scale = 0` from an integer literal.
    fn dqa(n: i64) -> Dqa {
        Dqa::new(n, 0).expect("scale=0 always valid")
    }

    /// The purpose this module's proofs are made under.
    ///
    /// Installing the verification requirements here keeps every test in
    /// this module independent of the order the harness happens to run them
    /// in. The purpose registry and the algorithm registry are **process-wide**,
    /// and a test that verifies a proof must not depend on another test
    /// having installed the algorithm first — that dependence is a race, and
    /// it loses under a different scheduler.
    fn purpose() -> octo_ident::ProofPurpose {
        crate::holder::install_verification_requirements();
        paid_query_purpose()
    }

    fn context() -> ProofContext {
        octo_ident::request_context(PAID_QUERY_REQUEST_DOMAIN, b"ledger-test")
    }

    /// A holder whose possession has been **proved**.
    ///
    /// The ledger's APIs take an authenticated identity, and an
    /// authenticated identity cannot be asserted — it is only produced by
    /// a verification that succeeded. The fixture signs, so the identity
    /// it returns is one the substrate verified.
    fn sample_holder(seed: u8) -> AuthenticatedIdentity {
        octo_algo_ed25519::test_helpers::sample_authenticated_identity(seed, &purpose(), &context())
            .expect("the fixture signs")
    }

    /// A carrier for a holder whose proof does **not** verify — the proof
    /// is made under a different context, so the body the verifier
    /// recomputes does not match the body the holder signed.
    fn holder_with_a_bad_proof() -> LedgerHolder {
        let seed = 31u8;
        let public_key = octo_algo_ed25519::test_helpers::sample_public_key(seed);
        let other_context =
            octo_ident::request_context(PAID_QUERY_REQUEST_DOMAIN, b"a-different-request");
        let proof =
            octo_algo_ed25519::test_helpers::sample_proof_over(seed, &purpose(), &other_context);
        LedgerHolder::new(public_key, proof, purpose(), context())
    }

    #[test]
    fn seed_and_deduct_round_trip() {
        let l = InMemorySpendLedger::new();
        let h = sample_holder(41);
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(1_000)).unwrap();
        assert_eq!(l.try_deduct(&h, &m, dqa(250)).unwrap(), dqa(750));
        assert_eq!(l.try_deduct(&h, &m, dqa(250)).unwrap(), dqa(500));
    }

    #[test]
    fn deduct_unknown_holder_errors() {
        let l = InMemorySpendLedger::new();
        let h = sample_holder(42);
        let m = sample_macaroon_id();
        let err = l.try_deduct(&h, &m, dqa(1)).unwrap_err();
        assert_eq!(err, SpendLedgerError::UnknownHolder);
    }

    #[test]
    fn deduct_insufficient_balance_carries_amounts() {
        let l = InMemorySpendLedger::new();
        let h = sample_holder(43);
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(100)).unwrap();
        let err = l.try_deduct(&h, &m, dqa(600)).unwrap_err();
        assert_eq!(
            err,
            SpendLedgerError::InsufficientBalance {
                balance: dqa(100),
                cost: dqa(600)
            }
        );
    }

    #[test]
    fn balance_returns_none_for_unknown_holder() {
        let l = InMemorySpendLedger::new();
        let h = sample_holder(44);
        let m = sample_macaroon_id();
        assert_eq!(l.balance(&h, &m).unwrap(), None);
    }

    /// The row is filed under the **derived** DID — the ledger's key is
    /// computed from the key, never taken from a caller.
    #[test]
    fn the_row_is_filed_under_the_derived_did() {
        let l = InMemorySpendLedger::new();
        let h = sample_holder(45);
        let m = sample_macaroon_id();
        l.seed(&h, &m, dqa(1_000)).unwrap();
        let derived = octo_ident::canonical_did_from_key(h.public_key());
        assert_eq!(h.did(), &derived);
        assert_eq!(l.balance(&h, &m).unwrap(), Some(dqa(1_000)));
    }

    /// The **write path** refuses a request that carries no key, and the
    /// refusal is not reported as an unknown holder: the two are
    /// different failures, and a ledger that reported a missing key as a
    /// missing balance would hide the absence behind a lookup miss.
    #[test]
    fn the_write_path_refuses_a_holder_it_cannot_derive() {
        let holder = LedgerHolder::without_key(purpose(), context());
        let err = authenticate_holder(&holder).unwrap_err();
        assert_eq!(err, SpendLedgerError::NoKeySupplied);
        assert_ne!(err, SpendLedgerError::UnknownHolder);
    }

    /// The **drain path** refuses the same way, and a proof that does not
    /// verify is reported as a proof failure — never as a missing
    /// balance.
    #[test]
    fn the_drain_path_reports_a_proof_failure_as_a_proof_failure() {
        let l = InMemorySpendLedger::new();
        let m = sample_macaroon_id();
        let holder = holder_with_a_bad_proof();
        let err = authenticate_holder(&holder).unwrap_err();
        assert_eq!(err, SpendLedgerError::ProofInvalid);
        assert_ne!(err, SpendLedgerError::UnknownHolder);
        // And nothing was charged: the holder's row was never reached.
        assert_eq!(l.balance(&sample_holder(31), &m).unwrap(), None);
    }

    /// A proof made for one request does not verify for another: the
    /// context is what binds a proof to its request.
    #[test]
    fn a_proof_from_another_request_does_not_verify() {
        let holder = holder_with_a_bad_proof();
        assert!(matches!(
            holder.authenticate(),
            Err(IdentityError::ProofInvalid)
        ));
    }
}
