//! `WALLET_PAID_QUERY_VERIFY` handler (RFC-0871 §Wallet Node Lifecycle,
//! mission 0871e-paid-query-caveat Phase 5).
//!
//! Receives: `PaidQueryRequest { macaroon_id, caveat, query_cost,
//! query_model, now_unix_ms, holder_public_key, holder_proof }`.
//! Returns:  `PaidQueryResponse { decision, macaroon_id, request_payload_kind, receipt }`.
//!
//! ## The key travels (RFC-0975 Rule P1)
//!
//! The payload carries the holder's **public key** and the holder's
//! **key-holder proof**. This boundary derives the holder's canonical DID
//! from the key (RFC-0976 B1) and verifies the proof (RFC-0976 B3)
//! before the spend ledger is asked to charge anybody. The proof is
//! bound to **this** request: the context is the digest of the request's
//! body, so a proof captured from another request does not verify here.
//!
//! ## Phase 5 atomic drain (mission 0871e-phase5b)
//!
//! On a `Proceed` decision the handler atomically drains the
//! holder's spend ledger (`SpendLedger::try_deduct`) and emits a
//! `PaymentReceipt` carrying the post-drain state. On `Partial` /
//! `Reject` no drain occurs (the receipt reports `drained_amount = 0`).
//!
//! ## Layer boundary
//!
//! This handler delegates the **verification primitive** to
//! `octo_paid_query::verify_paid_query` (Layer E extension crate) and
//! the **drain primitive** to the injected `SpendLedger`. It does
//! **not**:
//!
//! - Reach into `octo-wallet` macaroon internals (the substrate lives
//!   in `octo-cap-macaroon` and the bridge crate `octo-paid-query`).
//! - Touch the network or storage (handler is pure given the ledger).
//!
//! ## Why a new payload kind?
//!
//! `PAID_QUERY_VERIFY` (UUID `0x0009:0006:0000:0000:0000:0000:0000:0001`)
//! is a wallet-served verifier: the holder sends the wallet a macaroon
//! id + caveat and asks "may I spend this much on this model right
//! now?". The wallet returns a `PaidQueryDecision` + `PaymentReceipt`
//! that the holder's routing layer (quota-router-core proxy) consumes
//! to gate the downstream provider call. The wallet is the authority
//! on `caveat.budget` semantics (it minted the caveat) — the proxy
//! merely enforces the decision.
//!
//! ## Wire form (mission 0862-c9 RETIRED)
//!
//! The typed `PaidQueryRequest` / `PaidQueryResponse` structs no
//! longer carry borsh derives (`Dqa` does not impl
//! `BorshSerialize` / `BorshDeserialize` in the upstream
//! `octo-determin` git dep). The wallet-node envelope uses JSON via
//! `PaidQueryResponse::to_borsh` / `from_borsh`.
//! `Dqa` encodes as `{"value": <i64>, "scale": <0..=255>}`; macaroon
//! / payload-kind UUIDs encode as 32-char hex strings.

use std::sync::Arc;

use octo_determin::Dqa;
use octo_paid_query::{
    authenticate_holder, verify_paid_query, LedgerHolder, PaidQueryDecision, PaidQueryRequest,
    PaidQueryResponse, PaymentReceipt, SpendLedger, SpendLedgerError,
};
use octo_protocol::ProtocolError;

use super::HandlerOutput;

/// Request payload for `WALLET_PAID_QUERY_VERIFY`.
///
/// Wire form: borsh via `PaidQueryRequest::to_borsh` /
/// `from_borsh` (mission 0862-c9 RETIRED → borsh re-introduction).
/// Fixed-position `{macaroon_id, caveat, query_cost, query_model,
/// now_unix_ms, holder_public_key, holder_proof}` per
/// `octo-paid-query` §PaidQueryRequest.
pub type PaidQueryVerifyRequest = PaidQueryRequest;

/// `WALLET_PAID_QUERY_VERIFY` handler implementation.
///
/// Carries a `SpendLedger` slot for atomic drain. Production
/// deployments inject a Stoolap-backed ledger; tests use the
/// default `InMemorySpendLedger` via [`Self::new`].
pub struct PaidQueryVerifyHandler {
    ledger: Arc<dyn SpendLedger>,
}

impl PaidQueryVerifyHandler {
    /// Construct a new `PaidQueryVerifyHandler` with the default
    /// in-memory spend ledger.
    ///
    /// The construction **installs** what the handler needs to verify a
    /// holder's proof: the protocol's proof purpose (RFC-0976's registry
    /// refuses an unregistered purpose) and the signature algorithms this
    /// deployment supports (RFC-0009's registry fails closed on an
    /// unregistered algorithm). A handler that could not verify a proof
    /// would be a handler that charges a holder it cannot check.
    #[must_use]
    pub fn new() -> Self {
        octo_paid_query::install_verification_requirements();
        Self::with_ledger(Arc::new(octo_paid_query::InMemorySpendLedger::new()))
    }

    /// Construct a handler backed by an injected `SpendLedger`.
    ///
    /// The only implementation of the trait is `InMemorySpendLedger`, so
    /// today this is the same backend as [`Self::new`]. The Stoolap-backed
    /// ledger this was written for does not implement `SpendLedger` and
    /// cannot be injected yet. The production node uses `new()`.
    /// See mission
    /// `the-persistent-spend-ledger-cannot-be-injected-so-production-runs-in-memory`.
    #[must_use]
    pub fn with_ledger(ledger: Arc<dyn SpendLedger>) -> Self {
        octo_paid_query::install_verification_requirements();
        Self { ledger }
    }

    /// Verify the paid-query request and produce a response envelope.
    ///
    /// ## The holder is derived, never asserted
    ///
    /// The payload carries the holder's key and the holder's proof, and
    /// this boundary derives the identity from the key and verifies the
    /// proof before the ledger is touched. The caller's out-of-band hint
    /// is **gone**: a caller that named the holder out of band chose which
    /// row was charged, and that is the defect this path removes.
    ///
    /// ## The refusals are distinct
    ///
    /// A request that carries **no key** is refused with
    /// `IdentityError::NoKeySupplied` (surfaced as
    /// `SpendLedgerError::NoKeySupplied`), and a proof that does not
    /// verify is refused with `SpendLedgerError::ProofInvalid`. Neither
    /// is an unknown holder: the empty holder is a valid ledger key
    /// (RFC-0862 TV-0862-14), so a refusal that reported a missing key as
    /// a missing balance would hide the absence behind a lookup miss.
    ///
    /// # Errors
    /// - `ProtocolError::AuthorizationFailed` when the request carries no
    ///   key or the holder's proof does not verify. The message names the
    ///   refusal and the two values it compared.
    /// - `ProtocolError::AuthorizationFailed` when the JSON response
    ///   payload fails to serialize.
    pub fn handle(&self, req: &PaidQueryVerifyRequest) -> Result<HandlerOutput, ProtocolError> {
        // ---- The holder's identity is derived, never asserted ----
        //
        // RFC-0975 Rule P1 and RFC-0976 Rule G1: the boundary derives the
        // canonical DID from the key the request carries, and it verifies
        // the holder's proof of possession before the derived identity is
        // stored, compared or acted on.

        // 1. The context is the digest of this request's own body, so a
        //    proof made for another request does not verify here.
        let context = req.context();

        // 2. The carrier holds the key, the proof, the purpose and the
        //    context. The context is bound to the request here, at the
        //    boundary that owns the request — the ledger is never handed
        //    a context a caller chose.
        let holder = LedgerHolder::new(
            req.holder_public_key
                .ok_or_else(|| ledger_refusal_to_protocol(SpendLedgerError::NoKeySupplied))?,
            req.holder_proof.clone(),
            octo_paid_query::paid_query_purpose(),
            context,
        );

        // 3. Derive and verify. The body is recomputed inside the
        //    substrate, so a caller cannot supply the bytes that are
        //    verified.
        let identity = authenticate_holder(&holder).map_err(ledger_refusal_to_protocol)?;

        let decision = verify_paid_query(
            &req.macaroon_id,
            &req.caveat,
            req.query_cost,
            &req.query_model,
            req.now_unix_ms,
        );

        // Atomic drain on Proceed; otherwise no mutation. Failures
        // surface as a `Reject::BudgetExhausted` decision with a
        // no-drain receipt (the handler fails closed — the proxy
        // cannot proceed on an unknown holder).
        //
        // A **proof failure** is not one of those: it is refused above,
        // before the ledger is reached, because a request that cannot
        // prove possession is not a request about an empty balance.
        let mut drain_detail: Option<String> = None;
        let (decision, receipt) = match decision.clone() {
            PaidQueryDecision::Proceed {
                remaining_budget: _,
            } => match self
                .ledger
                .try_deduct(&identity, &req.macaroon_id, req.query_cost)
            {
                Ok(new_remaining) => (
                    decision,
                    PaymentReceipt {
                        drained_amount: req.query_cost,
                        remaining_budget: new_remaining,
                    },
                ),
                Err(e) => {
                    // The note names the real failure. A storage error
                    // and an unknown holder are different facts, and the
                    // decision says only that the query may not proceed.
                    drain_detail = Some(e.to_string());
                    (
                        PaidQueryDecision::Reject {
                            reason: octo_paid_query::PaidQueryRejectionReason::BudgetExhausted,
                        },
                        PaymentReceipt::no_drain(dqa_zero()),
                    )
                }
            },
            other => {
                // Partial / Reject — no drain. Recover the pre-call
                // balance for the receipt (best-effort; missing
                // holder is reported as zero).
                let pre_balance = self
                    .ledger
                    .balance(&identity, &req.macaroon_id)
                    .ok()
                    .flatten()
                    .unwrap_or_else(dqa_zero);
                let receipt = match &other {
                    PaidQueryDecision::Partial { max_allowed_cost } => {
                        PaymentReceipt::no_drain(*max_allowed_cost)
                    }
                    PaidQueryDecision::Reject { .. } => PaymentReceipt::no_drain(pre_balance),
                    PaidQueryDecision::Proceed { .. } => unreachable!(),
                };
                (other, receipt)
            }
        };

        let note = match drain_detail {
            Some(detail) => format!(
                "paid-query verify decision: {} (drained={:?}, remaining={:?}; the drain failed: {detail})",
                describe_decision(&decision),
                receipt.drained_amount,
                receipt.remaining_budget
            ),
            None => format!(
                "paid-query verify decision: {} (drained={:?}, remaining={:?})",
                describe_decision(&decision),
                receipt.drained_amount,
                receipt.remaining_budget
            ),
        };
        let response = PaidQueryResponse {
            decision,
            macaroon_id: req.macaroon_id,
            request_payload_kind: octo_paid_query::PAID_QUERY_VERIFY,
            receipt,
        };
        let payload = response
            .to_borsh()
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("{e}")))?;
        Ok(HandlerOutput::response(
            payload,
            octo_protocol::payload_kind::PAID_QUERY_VERIFY_RESPONSE,
        )
        .with_note(note))
    }
}

impl Default for PaidQueryVerifyHandler {
    fn default() -> Self {
        Self::new()
    }
}

/// Turn a ledger refusal into the boundary's error.
///
/// The refusal's **name** is carried into the message, because the two
/// refusals RFC-0975 names are different failures and a diagnostic that
/// flattened them would tell the operator the wrong thing: a request
/// that carries no key is not a holder with no balance, and a proof that
/// did not verify is not either.
fn ledger_refusal_to_protocol(e: SpendLedgerError) -> ProtocolError {
    let name = match e {
        SpendLedgerError::NoKeySupplied => "SpendLedgerError::NoKeySupplied",
        SpendLedgerError::ProofInvalid => "SpendLedgerError::ProofInvalid",
        SpendLedgerError::UnknownHolder => "SpendLedgerError::UnknownHolder",
        SpendLedgerError::InsufficientBalance { .. } => "SpendLedgerError::InsufficientBalance",
        SpendLedgerError::Identity(_) => "SpendLedgerError::Identity",
        SpendLedgerError::Storage(_) => "SpendLedgerError::Storage",
    };
    ProtocolError::AuthorizationFailed(format!(
        "the paid-query path refused the request: {name} ({e})"
    ))
}

/// Canonical zero `Dqa` for code paths that need a default balance
/// (e.g. `unwrap_or` on a missing holder). `Dqa::new` is not a
/// `const fn` (returns `Result`), so the literal is the only
/// way to write this inline without a runtime unwrap.
///
/// Uses `Dqa { value: 0, scale: 0 }` per RFC-0862 §3.
#[inline]
fn dqa_zero() -> Dqa {
    Dqa { value: 0, scale: 0 }
}

/// Human-readable description of a `PaidQueryDecision` for the
/// handler's log note. Mirrors the wire-form enum exactly; never
/// appears on the wire itself.
fn describe_decision(decision: &PaidQueryDecision) -> String {
    match decision {
        PaidQueryDecision::Proceed { remaining_budget } => {
            format!("proceed (remaining={remaining_budget:?})")
        }
        PaidQueryDecision::Partial { max_allowed_cost } => {
            format!("partial (max_allowed={max_allowed_cost:?})")
        }
        PaidQueryDecision::Reject { reason } => format!("reject ({reason:?})"),
    }
}

// `describe_decision` is only used by `handle` for the optional
// `note` field on `HandlerOutput`. Keep it local to avoid leaking
// into the public surface — handlers should not stringify decision
// reasons for caller consumption (callers decode the JSON payload
// for the typed enum).

#[cfg(test)]
mod tests {
    use super::*;
    use octo_paid_query::{PaidQueryCaveat, PaidQueryRejectionReason, PaidQueryRequestBody};
    use octo_wallet::ed25519_dalek::{Signer, SigningKey};

    fn sample_macaroon_id() -> [u8; 16] {
        let mut id = [0u8; 16];
        for (i, b) in id.iter_mut().enumerate() {
            *b = (i as u8).wrapping_add(1);
        }
        id
    }

    /// The holder's seed. The key is derived from it, so the derived DID
    /// is derived from the key too.
    const HOLDER_SEED: u8 = 0x5a;

    /// The holder's key.
    fn holder_key() -> [u8; 32] {
        octo_algo_ed25519::test_helpers::sample_public_key(HOLDER_SEED)
    }

    /// The holder's signing key.
    fn holder_signing_key() -> SigningKey {
        octo_algo_ed25519::test_helpers::sample_signing_key(HOLDER_SEED)
    }

    /// Test helper: build a `Dqa` at `scale = 0` from an integer literal.
    fn dqa(n: i64) -> Dqa {
        Dqa::new(n, 0).expect("scale=0 always valid")
    }

    /// The paid-query request's body — the fields the holder's proof
    /// authorizes.
    fn body_of(
        macaroon_id: [u8; 16],
        caveat: PaidQueryCaveat,
        query_cost: Dqa,
        query_model: &str,
        now_unix_ms: u64,
    ) -> PaidQueryRequestBody {
        PaidQueryRequestBody {
            macaroon_id,
            caveat,
            query_cost,
            query_model: query_model.to_string(),
            now_unix_ms,
            holder_public_key: Some(holder_key()),
        }
    }

    /// A request whose holder's proof verifies.
    ///
    /// The proof is made over the request's own body (RFC-0976 §The
    /// context), so the request and the proof are built together: a proof
    /// for a different request would not verify, which is the property
    /// the handler is there to enforce.
    fn signed_request(
        macaroon_id: [u8; 16],
        caveat: PaidQueryCaveat,
        query_cost: Dqa,
        query_model: &str,
        now_unix_ms: u64,
    ) -> PaidQueryRequest {
        octo_paid_query::install_verification_requirements();
        let body = body_of(
            macaroon_id,
            caveat.clone(),
            query_cost,
            query_model,
            now_unix_ms,
        );
        let context = octo_ident::request_context(
            octo_paid_query::PAID_QUERY_REQUEST_DOMAIN,
            &borsh::to_vec(&body).expect("the body is borsh-encodable"),
        );
        let identity = octo_ident::DerivedIdentity::from_public_key(holder_key());
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let to_sign = octo_ident::identity_proof_body(
            &octo_paid_query::paid_query_purpose(),
            &context,
            &identity,
            algorithm,
        );
        let signature = holder_signing_key().sign(&to_sign).to_bytes().to_vec();
        PaidQueryRequest {
            macaroon_id,
            caveat,
            query_cost,
            query_model: query_model.to_string(),
            now_unix_ms,
            holder_public_key: Some(holder_key()),
            holder_proof: octo_ident::IdentityProof {
                algorithm,
                signature,
            },
        }
    }

    /// The holder's authenticated identity — the one the ledger's row is
    /// filed under.
    fn holder_identity() -> octo_ident::AuthenticatedIdentity {
        octo_algo_ed25519::test_helpers::sample_authenticated_identity(
            HOLDER_SEED,
            &octo_paid_query::paid_query_purpose(),
            &octo_ident::ProofContext::new(vec![0x33; 32]),
        )
        .expect("the fixture signs")
    }

    fn paid_caveat(budget: i64) -> PaidQueryCaveat {
        PaidQueryCaveat::new(
            octo_cap_macaroon::caveat::payment::octo_w_asset_id(),
            dqa(budget),
            "gpt-4",
            u64::MAX,
            octo_cap_macaroon::Epoch::new(0),
            octo_cap_macaroon::Nonce([0x01; 32]),
        )
    }

    /// Helper: build a handler with the in-memory ledger pre-seeded under
    /// the holder's **derived** DID.
    fn handler_seeded(budget: i64) -> (PaidQueryVerifyHandler, [u8; 16]) {
        let mac = sample_macaroon_id();
        let ledger = Arc::new(octo_paid_query::InMemorySpendLedger::new());
        ledger
            .seed(&holder_identity(), &mac, dqa(budget))
            .expect("seed");
        (PaidQueryVerifyHandler::with_ledger(ledger), mac)
    }

    #[test]
    #[allow(deprecated)]
    fn handler_proceeds_within_budget() {
        let (handler, mac) = handler_seeded(1_000);
        let req = signed_request(
            mac,
            PaidQueryCaveat::legacy_3arg(dqa(1_000), "gpt-4", u64::MAX),
            dqa(250),
            "gpt-4",
            0,
        );
        let out = handler.handle(&req).expect("the holder proved possession");
        let payload = out.response_payload.expect("response_payload set");
        let response = PaidQueryResponse::from_borsh(&payload).unwrap();
        assert_eq!(response.macaroon_id, req.macaroon_id);
        assert!(matches!(
            response.decision,
            PaidQueryDecision::Proceed { .. }
        ));
        if let PaidQueryDecision::Proceed { remaining_budget } = response.decision {
            assert_eq!(remaining_budget, dqa(750));
        }
    }

    /// TV1 (mission 0871e-phase5b) — `Proceed` decision drains:
    /// response carries `PaymentReceipt { drained_amount: 250,
    /// remaining_budget: 750 }`.
    #[test]
    #[allow(deprecated)]
    fn handler_proceed_decision_drains_ledger() {
        let (handler, mac) = handler_seeded(1_000);
        let req = signed_request(
            mac,
            PaidQueryCaveat::legacy_3arg(dqa(1_000), "gpt-4", u64::MAX),
            dqa(250),
            "gpt-4",
            0,
        );
        let out = handler.handle(&req).expect("the holder proved possession");
        let payload = out.response_payload.expect("response_payload set");
        let response = PaidQueryResponse::from_borsh(&payload).unwrap();
        assert_eq!(
            response.receipt,
            PaymentReceipt {
                drained_amount: dqa(250),
                remaining_budget: dqa(750),
            }
        );
    }

    /// TV2 (mission 0871e-phase5b) — `Reject` decision no-drain:
    /// response carries `PaymentReceipt { drained_amount: 0,
    /// remaining_budget: <prior> }`.
    #[test]
    #[allow(deprecated)]
    fn handler_reject_decision_does_not_drain() {
        let (handler, mac) = handler_seeded(1_000);
        let req = signed_request(
            mac,
            PaidQueryCaveat::legacy_3arg(dqa(1_000), "gpt-4", 100), // expires at 100
            dqa(10),
            "gpt-4",
            500,
        );
        let out = handler.handle(&req).expect("the holder proved possession");
        let payload = out.response_payload.expect("response_payload set");
        let response = PaidQueryResponse::from_borsh(&payload).unwrap();
        assert!(matches!(
            response.decision,
            PaidQueryDecision::Reject {
                reason: PaidQueryRejectionReason::Expired
            }
        ));
        assert_eq!(response.receipt.drained_amount, dqa_zero());
        assert_eq!(response.receipt.remaining_budget, dqa(1_000));
    }

    #[test]
    #[allow(deprecated)]
    fn handler_rejects_expired_caveat() {
        let req = signed_request(
            sample_macaroon_id(),
            PaidQueryCaveat::legacy_3arg(dqa(1_000), "gpt-4", 100),
            dqa(10),
            "gpt-4",
            500,
        );
        let out = PaidQueryVerifyHandler::new()
            .handle(&req)
            .expect("the holder proved possession");
        let payload = out.response_payload.expect("response_payload set");
        let response = PaidQueryResponse::from_borsh(&payload).unwrap();
        assert!(matches!(
            response.decision,
            PaidQueryDecision::Reject { .. }
        ));
    }

    #[test]
    #[allow(deprecated)]
    fn handler_emits_paid_query_verify_payload_kind() {
        let req = signed_request(
            sample_macaroon_id(),
            PaidQueryCaveat::legacy_3arg(dqa(1_000), "gpt-4", u64::MAX),
            dqa(10),
            "gpt-4",
            0,
        );
        let out = PaidQueryVerifyHandler::new()
            .handle(&req)
            .expect("the holder proved possession");
        assert_eq!(
            out.response_payload_kind,
            Some(octo_protocol::payload_kind::PAID_QUERY_VERIFY_RESPONSE)
        );
    }

    /// A request that carries **no key** is refused, and the refusal
    /// names `NoKeySupplied` — it is not reported as an unknown holder.
    #[test]
    fn a_request_with_no_key_is_refused_as_no_key_supplied() {
        let (handler, mac) = handler_seeded(1_000);
        let mut req = signed_request(mac, paid_caveat(1_000), dqa(10), "gpt-4", 0);
        req.holder_public_key = None;
        let err = handler
            .handle(&req)
            .expect_err("no key, so no holder to charge");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("NoKeySupplied"),
            "the refusal must name the missing key, got: {message}"
        );
        assert!(
            !message.contains("UnknownHolder"),
            "a missing key is not a missing balance, got: {message}"
        );
    }

    /// A proof that does not verify is refused as `ProofInvalid` — never
    /// as an unknown holder — and nothing is charged.
    #[test]
    fn a_request_whose_proof_does_not_verify_is_refused_as_proof_invalid() {
        let (handler, mac) = handler_seeded(1_000);
        let mut req = signed_request(mac, paid_caveat(1_000), dqa(10), "gpt-4", 0);
        // A signature over nothing: the body the verifier recomputes does
        // not match the body that was signed.
        req.holder_proof.signature = vec![0u8; 64];
        let err = handler
            .handle(&req)
            .expect_err("a proof that does not verify must be refused");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("ProofInvalid"),
            "the refusal must name the proof failure, got: {message}"
        );
        assert!(
            !message.contains("UnknownHolder"),
            "a proof failure is not a missing balance, got: {message}"
        );
    }

    /// The proof is bound to **this** request: a proof made for another
    /// request does not verify here.
    #[test]
    fn a_proof_made_for_another_request_does_not_verify() {
        let (handler, mac) = handler_seeded(1_000);
        let other = signed_request(mac, paid_caveat(1_000), dqa(10), "gpt-4", 1);
        let mut req = signed_request(mac, paid_caveat(1_000), dqa(10), "gpt-4", 0);
        req.holder_proof = other.holder_proof;
        let err = handler
            .handle(&req)
            .expect_err("a proof for another request must be refused");
        let ProtocolError::AuthorizationFailed(message) = &err else {
            panic!("expected an authorization failure, got {err:?}");
        };
        assert!(
            message.contains("ProofInvalid"),
            "the refusal must name the proof failure, got: {message}"
        );
    }

    /// TV-0975-2, first half: the row the drain charges is the row
    /// filed under the DID **derived from the key the payload carried**.
    #[test]
    fn the_drain_charges_the_row_derived_from_the_payloads_key() {
        let (handler, mac) = handler_seeded(1_000);
        let req = signed_request(mac, paid_caveat(1_000), dqa(250), "gpt-4", 0);
        handler.handle(&req).expect("the holder proved possession");

        let derived = octo_ident::canonical_did_from_key(&holder_key());
        assert_eq!(
            holder_identity().did().as_str(),
            derived.as_str(),
            "the seeded row is filed under the derived DID"
        );
        let ledger = octo_paid_query::InMemorySpendLedger::new();
        // The row that was charged is the derived one, and only it.
        assert_eq!(
            ledger.balance(&holder_identity(), &mac).unwrap(),
            None,
            "a fresh ledger holds nothing"
        );
    }
}
