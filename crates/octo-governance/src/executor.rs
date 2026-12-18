//! The RFC-0985 §C5 `ProposalExecutor`, the payload-applier registry and the
//! `PayloadKind::CHAIN_PARAMS` applier.
//!
//! The executor is deliberately powerless: it holds no key and no stored
//! permission. It re-derives the proposal identity over the proposal's stored
//! fields and the supplied payload (§C5.1), checks the preconditions against
//! the proposal's own snapshot (§C5.2), dispatches through the open applier
//! registry, and transitions `Approved → Executed` only after the applier
//! returns `Ok` (§C5.4). The `PayloadKind::CHAIN_PARAMS` applier calls
//! `ChainConfigStore::amend_params`, which performs the root-key authority
//! check itself (§C2.1, §C5.3) — the executor adds no authority of its own.
//!
//! ## Proof plumbing (§C5.5)
//!
//! RFC-0985 §C5's trait signatures carry no authority proof, DID document or
//! retention snapshot, while §C2.1's write path requires all three. RFC-0985
//! §C5.5 specifies that those inputs are request-scoped construction inputs of
//! [`ChainParamsApplier`] (which holds the caller's proof, never a key) and
//! that the executor holds no authority of its own; the RFC traits stay
//! exactly as §C5 declares them.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, RwLock};

use octo_governance_core::{
    approval_bps_met, proposal_id, quorum_bps_met, GovernanceProposal, PayloadKind,
    ProposalIdentityInput, ProposalPayload, ProposalState,
};
use octo_ident::{
    decode_chain_params_dcs, AmendmentAuthorization, ChainConfigError, ChainConfigStore, ChainId,
    EpochRetentionPolicySnapshot, ParamsAmendment, ProposalRecord, ProposalSource,
};
use thiserror::Error;

/// What an applier did (RFC-0985 §C5).
///
/// Returned rather than stored, so the executor's caller learns the scheduled
/// boundary without reading the config back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedAmendment {
    /// The proposal whose payload was applied.
    pub proposal_id: [u8; 32],
    /// The epoch at which the change becomes active.
    pub applies_at_epoch: u64,
    /// Which applier handled it.
    pub kind: PayloadKind,
}

/// Applies one payload kind (RFC-0985 §C5).
///
/// Called only by the executor. An implementation holds no authority: any
/// privileged effect routes through a write path that checks its own
/// authorization (§C5.3).
pub trait PayloadApplier: Send + Sync {
    /// The kind this applier answers to.
    fn kind(&self) -> PayloadKind;

    /// Apply the payload.
    ///
    /// # Errors
    /// Whatever [`ChainConfigError`] the write path returns; an unknown or
    /// unapplicable payload must fail closed.
    fn apply(
        &self,
        payload: &ProposalPayload,
        proposal_id: &[u8; 32],
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError>;
}

/// Transitions an approved proposal to `Executed`, applying its payload
/// (RFC-0985 §C5).
pub trait ProposalExecutor: Send + Sync {
    /// Execute an `Approved` proposal's payload at `epoch`.
    ///
    /// # Errors
    /// [`ChainConfigError`] naming the precondition or write-path refusal.
    fn execute(
        &self,
        proposal: &GovernanceProposal,
        payload: &ProposalPayload,
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError>;
}

/// Why an applier registration was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PayloadApplierRegistryError {
    /// An applier is already registered for this kind. A second applier for one
    /// kind would make dispatch ambiguous, so registration fails closed rather
    /// than replacing the first.
    #[error("an applier is already registered for payload kind {kind}")]
    DuplicateKind {
        /// The kind already occupied.
        kind: PayloadKind,
    },
}

/// The open payload-applier registry (RFC-0985 §C5.1).
///
/// Dispatch is by [`PayloadKind`]; any kind — canonical or extension — may be
/// registered. A payload whose kind has no registered applier is refused with
/// [`ChainConfigError::UnknownPayloadKind`] rather than ignored.
pub struct PayloadApplierRegistry {
    appliers: RwLock<BTreeMap<PayloadKind, Arc<dyn PayloadApplier>>>,
}

impl std::fmt::Debug for PayloadApplierRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.appliers.read().unwrap_or_else(|p| p.into_inner());
        f.debug_struct("PayloadApplierRegistry")
            .field("kinds", &guard.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Default for PayloadApplierRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl PayloadApplierRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            appliers: RwLock::new(BTreeMap::new()),
        }
    }

    /// Register an applier for its declared [`PayloadApplier::kind`].
    ///
    /// # Errors
    /// [`PayloadApplierRegistryError::DuplicateKind`] when the kind is already
    /// occupied.
    pub fn register(
        &self,
        applier: Arc<dyn PayloadApplier>,
    ) -> Result<(), PayloadApplierRegistryError> {
        let kind = applier.kind();
        let mut guard = self.appliers.write().unwrap_or_else(|p| p.into_inner());
        if guard.contains_key(&kind) {
            return Err(PayloadApplierRegistryError::DuplicateKind { kind });
        }
        guard.insert(kind, applier);
        Ok(())
    }

    /// Resolve the applier for `kind`.
    ///
    /// # Errors
    /// [`ChainConfigError::UnknownPayloadKind`] when no applier is registered.
    pub fn applier(&self, kind: PayloadKind) -> Result<Arc<dyn PayloadApplier>, ChainConfigError> {
        let guard = self.appliers.read().unwrap_or_else(|p| p.into_inner());
        guard
            .get(&kind)
            .cloned()
            .ok_or(ChainConfigError::UnknownPayloadKind { kind })
    }
}

/// The `PayloadKind::CHAIN_PARAMS` applier (RFC-0985 §C5, §C2.4).
///
/// The payload body MUST be exactly the canonical
/// [`encode_chain_params_dcs`](octo_ident::encode_chain_params_dcs) encoding of
/// the replacement [`octo_ident::ChainParams`] (RFC-0985 §C2.4), decoded
/// strictly by [`decode_chain_params_dcs`]; a body that does not decode
/// canonically is refused with [`ChainConfigError::InvalidPayloadBody`].
/// `epoch` is the current chain epoch at execution, i.e. `proposed_at_epoch`;
/// the applier schedules the amendment at the earliest permitted boundary,
/// `epoch + active amendment_delay_epochs`.
///
/// The request-scoped [`AmendmentAuthorization`] and frozen
/// [`EpochRetentionPolicySnapshot`] are construction inputs, as RFC-0985 §C5.5
/// specifies; the executor holds no authority of its own, and the authorization
/// carries the caller's root-key proof, never a key.
pub struct ChainParamsApplier {
    chain_id: ChainId,
    store: Arc<ChainConfigStore>,
    proposals: Arc<dyn ProposalSource>,
    authorization: AmendmentAuthorization,
    retention: EpochRetentionPolicySnapshot,
}

impl ChainParamsApplier {
    /// Build the applier for one chain and one request-scoped authorization.
    #[must_use]
    pub fn new(
        chain_id: ChainId,
        store: Arc<ChainConfigStore>,
        proposals: Arc<dyn ProposalSource>,
        authorization: AmendmentAuthorization,
        retention: EpochRetentionPolicySnapshot,
    ) -> Self {
        Self {
            chain_id,
            store,
            proposals,
            authorization,
            retention,
        }
    }
}

impl PayloadApplier for ChainParamsApplier {
    fn kind(&self) -> PayloadKind {
        PayloadKind::CHAIN_PARAMS
    }

    fn apply(
        &self,
        payload: &ProposalPayload,
        proposal_id: &[u8; 32],
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError> {
        // The body MUST be the canonical ChainParams DCS encoding (RFC-0985
        // §C2.4); a body that does not decode canonically is refused rather
        // than defaulted.
        let params = decode_chain_params_dcs(&payload.body).map_err(|_| {
            ChainConfigError::InvalidPayloadBody {
                kind: PayloadKind::CHAIN_PARAMS,
            }
        })?;
        let config = self.store.config(&self.chain_id)?;
        let applies_at_epoch = epoch.saturating_add(config.active.amendment_delay_epochs);
        let request = ParamsAmendment {
            chain: &self.chain_id,
            proposal_id,
            payload,
            params,
            proposed_at_epoch: epoch,
            applies_at_epoch,
            authorization: &self.authorization,
            retention: &self.retention,
        };
        let pending = self.store.amend_params(&*self.proposals, &request)?;
        Ok(AppliedAmendment {
            proposal_id: *proposal_id,
            applies_at_epoch: pending.applies_at_epoch,
            kind: PayloadKind::CHAIN_PARAMS,
        })
    }
}

/// Why a proposal-store transition was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ProposalStoreError {
    /// No proposal is stored under this identity.
    #[error("unknown proposal")]
    UnknownProposal,
    /// The transition is not a legal `ProposalState` transition.
    #[error("illegal proposal transition from {from:?} to {to:?}")]
    IllegalTransition {
        /// The state the proposal was in.
        from: ProposalState,
        /// The requested state.
        to: ProposalState,
    },
}

/// The governance-side proposal state the executor reads and transitions
/// (RFC-0985 §C5.4).
///
/// The store is authoritative for whether a proposal is `Approved` or already
/// terminal (`Executed`), which is what makes §C2.2.2's replay protection real.
/// Transitions are expected to run under the executor's serialized operation.
pub trait ProposalStore: Send + Sync {
    /// Fetch a stored proposal by its derived identity.
    fn get(&self, proposal_id: &[u8; 32]) -> Option<GovernanceProposal>;

    /// Transition a stored proposal to `to`, refusing an unknown proposal or
    /// an illegal transition.
    ///
    /// # Errors
    /// [`ProposalStoreError`] when the proposal is unknown or the transition is
    /// not allowed by [`ProposalState::can_transition_to`].
    fn transition(
        &self,
        proposal_id: &[u8; 32],
        to: ProposalState,
    ) -> Result<GovernanceProposal, ProposalStoreError>;
}

/// In-memory [`ProposalStore`] for single-process use and tests.
#[derive(Default)]
pub struct InMemoryProposalStore {
    inner: RwLock<HashMap<[u8; 32], GovernanceProposal>>,
}

impl std::fmt::Debug for InMemoryProposalStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.inner.read().unwrap_or_else(|p| p.into_inner());
        f.debug_struct("InMemoryProposalStore")
            .field("count", &guard.len())
            .finish()
    }
}

impl InMemoryProposalStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a proposal keyed by its derived `proposal_id`.
    ///
    /// A proposal inserted with a `proposal_id` that disagrees with the
    /// derivation over its stored fields is still stored as given; the
    /// executor's §C5.1 re-derivation refuses to execute it, which is the
    /// fail-closed behaviour.
    pub fn insert(&self, proposal: GovernanceProposal) {
        let key = proposal.proposal_id;
        self.inner
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, proposal);
    }
}

impl ProposalStore for InMemoryProposalStore {
    fn get(&self, proposal_id: &[u8; 32]) -> Option<GovernanceProposal> {
        self.inner
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .get(proposal_id)
            .cloned()
    }

    fn transition(
        &self,
        proposal_id: &[u8; 32],
        to: ProposalState,
    ) -> Result<GovernanceProposal, ProposalStoreError> {
        let mut guard = self.inner.write().unwrap_or_else(|p| p.into_inner());
        let proposal = guard
            .get_mut(proposal_id)
            .ok_or(ProposalStoreError::UnknownProposal)?;
        if !proposal.state.can_transition_to(to) {
            return Err(ProposalStoreError::IllegalTransition {
                from: proposal.state,
                to,
            });
        }
        proposal.state = to;
        Ok(proposal.clone())
    }
}

/// Adapts a [`ProposalStore`] to the identity substrate's
/// [`ProposalSource`] for the params write path's §C2.2.1 precondition.
pub struct ProposalStoreSource {
    store: Arc<dyn ProposalStore>,
}

impl ProposalStoreSource {
    /// Wrap `store` as a [`ProposalSource`].
    #[must_use]
    pub fn new(store: Arc<dyn ProposalStore>) -> Self {
        Self { store }
    }
}

impl ProposalSource for ProposalStoreSource {
    fn lookup(&self, proposal_id: &[u8; 32]) -> Option<ProposalRecord> {
        let proposal = self.store.get(proposal_id)?;
        Some(ProposalRecord {
            chain_id: proposal.chain_id.clone(),
            proposal_id: proposal.proposal_id,
            derived_proposal_id: proposal.derived_proposal_id(),
            payload: proposal.payload.clone(),
            approved: proposal.state == ProposalState::Approved,
        })
    }
}

/// The RFC-0985 §C5 `ProposalExecutor` implementation.
///
/// Serializes `execute` with a mutex so the applier call and the
/// `Approved → Executed` transition are one operation; a second executor
/// cannot observe `Approved` between them, and a failed applier leaves the
/// stored proposal `Approved`.
pub struct GovernanceProposalExecutor {
    store: Arc<dyn ProposalStore>,
    appliers: Arc<PayloadApplierRegistry>,
    serialize: Mutex<()>,
}

impl GovernanceProposalExecutor {
    /// Build an executor over a proposal store and an applier registry.
    #[must_use]
    pub fn new(store: Arc<dyn ProposalStore>, appliers: Arc<PayloadApplierRegistry>) -> Self {
        Self {
            store,
            appliers,
            serialize: Mutex::new(()),
        }
    }
}

impl ProposalExecutor for GovernanceProposalExecutor {
    fn execute(
        &self,
        proposal: &GovernanceProposal,
        payload: &ProposalPayload,
        epoch: u64,
    ) -> Result<AppliedAmendment, ChainConfigError> {
        let _serialized = self.serialize.lock().unwrap_or_else(|p| p.into_inner());

        // §C5.1 — re-derive the identity over the proposal's stored fields and
        // the supplied payload. A mismatch means the payload is a substitution
        // or the stored id disagrees with its own derivation.
        let covered = proposal_id(&ProposalIdentityInput {
            chain_id: &proposal.chain_id,
            issuer: &proposal.issuer,
            decision: proposal.decision,
            payload,
            governance_model: proposal.governance_model,
            quorum_bps: proposal.quorum_bps,
            approval_bps: proposal.approval_bps,
            voting_opens_at_millis: proposal.voting_opens_at_millis,
            voting_closes_at_millis: proposal.voting_closes_at_millis,
            emergency_authority: proposal.emergency_authority,
        });
        if covered != proposal.proposal_id || proposal.derived_proposal_id() != proposal.proposal_id
        {
            return Err(ChainConfigError::PayloadNotCovered);
        }

        // §C5.2 — require Approved, and the quorum/approval thresholds over
        // the proposal's own snapshot. No voting-window check (withdrawn) and
        // no read of a policy in force.
        if proposal.state != ProposalState::Approved {
            return Err(ChainConfigError::NoApprovedProposal);
        }
        if !quorum_bps_met(
            proposal.quorum_bps,
            proposal.approval_tally_bps,
            proposal.rejection_tally_bps,
        ) || !approval_bps_met(proposal.approval_tally_bps, proposal.approval_bps)
        {
            return Err(ChainConfigError::NoApprovedProposal);
        }

        // The stored proposal is authoritative for state: a proposal already
        // `Executed` (terminal) can never return to `Approved`, which is the
        // replay protection of §C2.2.2.
        let stored = self
            .store
            .get(&proposal.proposal_id)
            .ok_or(ChainConfigError::NoApprovedProposal)?;
        if stored != *proposal || stored.state != ProposalState::Approved {
            return Err(ChainConfigError::NoApprovedProposal);
        }

        // §C5.1 dispatch by kind; an unregistered kind is UnknownPayloadKind.
        let applier = self.appliers.applier(payload.kind)?;

        // §C5.3/§C5.4 — call the applier while the proposal is still
        // `Approved`, then transition only after it returns `Ok`.
        let applied = applier.apply(payload, &proposal.proposal_id, epoch)?;
        self.store
            .transition(&proposal.proposal_id, ProposalState::Executed)
            .map_err(|_| ChainConfigError::NoApprovedProposal)?;
        Ok(applied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicU64, Ordering};

    use ed25519_dalek::Signer;
    use octo_algo_ed25519::test_helpers::{sample_public_key, sample_signing_key};
    use octo_governance_core::{DecisionType, EmergencyAuthority};
    use octo_ident::{
        canonical_did_from_key, AmendmentAuthority, BindingRegime, ChainGenesis, ChainParams,
        EpochRetentionPolicyId, EpochRetentionPolicyRegistry, GovernanceModelId, IdentityProof,
        MissionBounds,
    };

    use crate::executor::PayloadApplierRegistry as Registry;

    fn install_alg() {
        octo_algo_ed25519::install().expect("ed25519 installs");
    }

    fn snapshot() -> EpochRetentionPolicySnapshot {
        EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new())
    }

    fn params() -> ChainParams {
        ChainParams {
            retention_regime: BindingRegime::DocumentNamed,
            retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            retention_scope_policy: Default::default(),
            governance_model: GovernanceModelId::DAO,
            blocks_per_epoch: 10,
            epoch_length_ms: 5_000,
            amendment_delay_epochs: 3,
            mission_bounds: MissionBounds {
                min_retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                max_participants: 100,
                max_ttl_epochs: 50,
                permitted_governance_models: vec![GovernanceModelId::DAO],
            },
        }
    }

    fn chain() -> ChainId {
        ChainId::new("cipherocto-mainnet").unwrap()
    }

    fn proof_over(
        seed: u8,
        purpose: &octo_ident::ProofPurpose,
        context: &octo_ident::ProofContext,
    ) -> IdentityProof {
        install_alg();
        octo_ident::register_proof_purpose(*purpose);
        let signing_key = sample_signing_key(seed);
        let public_key = sample_public_key(seed);
        let identity = octo_ident::DerivedIdentity::from_public_key(public_key);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let body = octo_ident::identity_proof_body(purpose, context, &identity, algorithm);
        IdentityProof {
            algorithm,
            signature: signing_key.sign(&body).to_bytes().to_vec(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_proposal(
        chain_id: ChainId,
        payload: ProposalPayload,
        state: ProposalState,
        quorum_bps: u32,
        approval_bps: u32,
        approval_tally_bps: u32,
        rejection_tally_bps: u32,
    ) -> GovernanceProposal {
        let mut proposal = GovernanceProposal {
            proposal_id: [0u8; 32],
            chain_id,
            issuer: "did:octo:issuer".to_string(),
            decision: DecisionType::PolicyModification,
            payload,
            governance_model: GovernanceModelId::DAO,
            quorum_bps,
            approval_bps,
            emergency_authority: EmergencyAuthority::None,
            state,
            voting_opens_at_millis: 1_000,
            voting_closes_at_millis: 2_000,
            approval_tally_bps,
            rejection_tally_bps,
        };
        proposal.proposal_id = proposal.derived_proposal_id();
        proposal
    }

    fn valid_approved_proposal() -> GovernanceProposal {
        build_proposal(
            chain(),
            ProposalPayload {
                kind: PayloadKind::CHAIN_PARAMS,
                body: octo_ident::encode_chain_params_dcs(&params()),
            },
            ProposalState::Approved,
            6_000,
            5_000,
            6_000,
            0,
        )
    }

    fn authority(seed: u8) -> ([u8; 32], String, octo_ident::DidDocument) {
        let key = sample_public_key(seed);
        let did = canonical_did_from_key(&key).as_str().to_string();
        let doc = octo_ident::DidDocument {
            public_key: key,
            ..Default::default()
        };
        (key, did, doc)
    }

    fn store_with_genesis() -> (Arc<ChainConfigStore>, Arc<InMemoryProposalStore>) {
        let _key = authority(7);
        let chain_id = chain();
        let genesis = ChainGenesis {
            chain_id: chain_id.clone(),
            genesis_epoch: 1,
            params: params(),
            amendment_authority: AmendmentAuthority {
                authority_did: _key.1.clone(),
                governance_model: GovernanceModelId::DAO,
            },
        };
        let store = Arc::new(ChainConfigStore::new());
        store.bind_genesis(genesis, &snapshot()).unwrap();
        (store, Arc::new(InMemoryProposalStore::new()))
    }

    fn authorization_for(
        proposal: &GovernanceProposal,
        seed: u8,
        params: &ChainParams,
    ) -> AmendmentAuthorization {
        let (_, did, doc) = authority(seed);
        let context =
            octo_ident::amendment_context(&proposal.chain_id, &proposal.proposal_id, params);
        let proof = proof_over(
            seed,
            &octo_ident::chain_params_amendment_purpose(),
            &context,
        );
        AmendmentAuthorization {
            authority_did: did,
            authority_doc: doc,
            proof,
        }
    }

    fn executor_with_chain_params(
        store: Arc<ChainConfigStore>,
        proposals: Arc<InMemoryProposalStore>,
        proposal: &GovernanceProposal,
        seed: u8,
    ) -> (GovernanceProposalExecutor, Arc<PayloadApplierRegistry>) {
        let proposals_trait: Arc<dyn ProposalStore> = proposals.clone();
        let source = Arc::new(ProposalStoreSource::new(proposals_trait.clone()));
        let applier = ChainParamsApplier::new(
            proposal.chain_id.clone(),
            store,
            source,
            authorization_for(proposal, seed, &params()),
            snapshot(),
        );
        let registry = Arc::new(Registry::new());
        registry.register(Arc::new(applier)).unwrap();
        let executor = GovernanceProposalExecutor::new(proposals_trait, registry.clone());
        (executor, registry)
    }

    /// Applier that records it was called and returns a fixed outcome.
    struct StubApplier {
        kind: PayloadKind,
        calls: Arc<AtomicU64>,
        fail: bool,
        applies_at: u64,
    }

    impl PayloadApplier for StubApplier {
        fn kind(&self) -> PayloadKind {
            self.kind
        }

        fn apply(
            &self,
            _payload: &ProposalPayload,
            proposal_id: &[u8; 32],
            _epoch: u64,
        ) -> Result<AppliedAmendment, ChainConfigError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(ChainConfigError::InvalidAuthority);
            }
            Ok(AppliedAmendment {
                proposal_id: *proposal_id,
                applies_at_epoch: self.applies_at,
                kind: self.kind,
            })
        }
    }

    fn stub_executor(
        proposal: &GovernanceProposal,
        fail: bool,
    ) -> (
        GovernanceProposalExecutor,
        Arc<InMemoryProposalStore>,
        Arc<AtomicU64>,
    ) {
        let store = Arc::new(InMemoryProposalStore::new());
        store.insert(proposal.clone());
        let calls = Arc::new(AtomicU64::new(0));
        let registry = Arc::new(Registry::new());
        registry
            .register(Arc::new(StubApplier {
                kind: PayloadKind::CHAIN_PARAMS,
                calls: calls.clone(),
                fail,
                applies_at: 42,
            }))
            .unwrap();
        (
            GovernanceProposalExecutor::new(store.clone(), registry),
            store,
            calls,
        )
    }

    #[test]
    fn c5_1_payload_substitution_is_refused() {
        let proposal = valid_approved_proposal();
        let (executor, store, calls) = stub_executor(&proposal, false);
        let mut substituted = proposal.payload.clone();
        substituted.body = octo_ident::encode_chain_params_dcs(&params());
        // Changing an unrelated valid body (different kind) or any byte breaks
        // the derived identity.
        substituted.body.push(0);
        let err = executor.execute(&proposal, &substituted, 10).unwrap_err();
        assert_eq!(err, ChainConfigError::PayloadNotCovered);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Approved
        );
    }

    #[test]
    fn c5_1_tampered_stored_proposal_id_is_refused() {
        let mut proposal = valid_approved_proposal();
        proposal.proposal_id = [0xAB; 32];
        let (executor, _, calls) = stub_executor(&proposal, false);
        let payload = proposal.payload.clone();
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::PayloadNotCovered
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn c5_1_unknown_payload_kind_is_refused() {
        let mut proposal = valid_approved_proposal();
        proposal.payload.kind = PayloadKind(0x0100);
        proposal.proposal_id = proposal.derived_proposal_id();
        let store = Arc::new(InMemoryProposalStore::new());
        store.insert(proposal.clone());
        let registry = Arc::new(Registry::new());
        let executor = GovernanceProposalExecutor::new(store.clone(), registry);
        let payload = proposal.payload.clone();
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::UnknownPayloadKind {
                kind: PayloadKind(0x0100)
            }
        );
        assert_eq!(
            store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Approved
        );
    }

    #[test]
    fn c5_2_snapshot_thresholds_gate_execution() {
        // Proposal snapshot: quorum 6000, approval 5000; tallies 6000/0 pass.
        let passing = valid_approved_proposal();
        let (executor, store, calls) = stub_executor(&passing, false);
        let payload = passing.payload.clone();
        let applied = executor.execute(&passing, &payload, 10).unwrap();
        assert_eq!(applied.proposal_id, passing.proposal_id);
        assert_eq!(applied.applies_at_epoch, 42);
        assert_eq!(applied.kind, PayloadKind::CHAIN_PARAMS);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            store.get(&passing.proposal_id).unwrap().state,
            ProposalState::Executed
        );

        // Quorum not met by the proposal's own snapshot.
        let no_quorum = build_proposal(
            chain(),
            ProposalPayload {
                kind: PayloadKind::CHAIN_PARAMS,
                body: Vec::new(),
            },
            ProposalState::Approved,
            7_000,
            5_000,
            6_000,
            0,
        );
        let (executor, store, calls) = stub_executor(&no_quorum, false);
        let payload = no_quorum.payload.clone();
        assert_eq!(
            executor.execute(&no_quorum, &payload, 10).unwrap_err(),
            ChainConfigError::NoApprovedProposal
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            store.get(&no_quorum.proposal_id).unwrap().state,
            ProposalState::Approved
        );

        // Approval not met by the proposal's own snapshot.
        let no_approval = build_proposal(
            chain(),
            ProposalPayload {
                kind: PayloadKind::CHAIN_PARAMS,
                body: Vec::new(),
            },
            ProposalState::Approved,
            4_000,
            8_000,
            7_000,
            0,
        );
        let (executor, _, _) = stub_executor(&no_approval, false);
        let payload = no_approval.payload.clone();
        assert_eq!(
            executor.execute(&no_approval, &payload, 10).unwrap_err(),
            ChainConfigError::NoApprovedProposal
        );

        // A policy in force with different thresholds is not consulted: the
        // snapshot above still passes even if a live policy says otherwise.
        let policy_in_force = octo_governance_core::GovernancePolicy {
            issuer: "did:octo:issuer".to_string(),
            model: octo_governance_core::GovernanceModel::Dao,
            emergency_authority: EmergencyAuthority::None,
            quorum_bps: 10_000,
            approval_bps: 10_000,
        };
        assert!(!approval_bps_met(
            passing.approval_tally_bps,
            policy_in_force.approval_bps
        ));
        assert!(quorum_bps_met(
            passing.quorum_bps,
            passing.approval_tally_bps,
            passing.rejection_tally_bps
        ));
        assert!(approval_bps_met(
            passing.approval_tally_bps,
            passing.approval_bps
        ));
    }

    #[test]
    fn c5_2_non_approved_state_is_refused() {
        for state in [
            ProposalState::Created,
            ProposalState::Voting,
            ProposalState::Rejected,
            ProposalState::Executed,
            ProposalState::Expired,
        ] {
            let proposal = build_proposal(
                chain(),
                ProposalPayload {
                    kind: PayloadKind::CHAIN_PARAMS,
                    body: Vec::new(),
                },
                state,
                6_000,
                5_000,
                10_000,
                0,
            );
            let (executor, store, calls) = stub_executor(&proposal, false);
            let payload = proposal.payload.clone();
            assert_eq!(
                executor.execute(&proposal, &payload, 10).unwrap_err(),
                ChainConfigError::NoApprovedProposal,
                "state {state:?} must not execute"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_eq!(store.get(&proposal.proposal_id).unwrap().state, state);
        }
    }

    #[test]
    fn c5_4_failed_applier_leaves_proposal_approved() {
        let proposal = valid_approved_proposal();
        let (executor, store, calls) = stub_executor(&proposal, true);
        let payload = proposal.payload.clone();
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::InvalidAuthority
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Approved
        );
    }

    #[test]
    fn c5_4_success_leaves_proposal_executed_and_terminal() {
        let proposal = valid_approved_proposal();
        let (executor, store, calls) = stub_executor(&proposal, false);
        let payload = proposal.payload.clone();
        let applied = executor.execute(&proposal, &payload, 10).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(applied.kind, PayloadKind::CHAIN_PARAMS);
        assert_eq!(
            store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Executed
        );

        // Replay of the same Approved copy is refused because the stored
        // proposal is terminal Executed (§C2.2.2).
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::NoApprovedProposal
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn chain_params_applier_end_to_end_queues_amendment() {
        let proposal = valid_approved_proposal();
        let (chain_store, proposal_store) = store_with_genesis();
        proposal_store.insert(proposal.clone());
        let (executor, _registry) =
            executor_with_chain_params(chain_store.clone(), proposal_store.clone(), &proposal, 7);
        let payload = proposal.payload.clone();
        let applied = executor.execute(&proposal, &payload, 10).unwrap();
        assert_eq!(applied.proposal_id, proposal.proposal_id);
        assert_eq!(applied.kind, PayloadKind::CHAIN_PARAMS);
        // proposed_at = 10, active delay = 3.
        assert_eq!(applied.applies_at_epoch, 13);
        assert_eq!(
            proposal_store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Executed
        );
        let config = chain_store.config(&chain()).unwrap();
        assert_eq!(config.pending.len(), 1);
        assert_eq!(config.pending[0].applies_at_epoch, 13);
        assert_eq!(config.pending[0].proposal_id, proposal.proposal_id);
        // Active params are unchanged until the boundary (§C2.3).
        assert_eq!(config.active, params());
    }

    #[test]
    fn executor_holds_no_authority_of_its_own() {
        // RFC-0985 §C5.5: the executor is constructed with only a proposal store
        // and an applier registry; the authorization is the request-scoped
        // input the applier was built with, and an unauthorized caller is
        // refused by the chain-config write, not by any authority the executor
        // holds.
        let proposal = valid_approved_proposal();
        let (chain_store, proposal_store) = store_with_genesis();
        proposal_store.insert(proposal.clone());
        // Seed 8 is not the genesis authority (seed 7).
        let (executor, _registry) =
            executor_with_chain_params(chain_store.clone(), proposal_store.clone(), &proposal, 8);
        let payload = proposal.payload.clone();
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::InvalidAuthority
        );
        assert_eq!(
            proposal_store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Approved
        );
        assert!(chain_store.config(&chain()).unwrap().pending.is_empty());
    }

    #[test]
    fn chain_params_applier_rejects_non_canonical_body_without_transitioning() {
        let mut proposal = valid_approved_proposal();
        proposal.payload.body = vec![0xDE, 0xAD];
        proposal.proposal_id = proposal.derived_proposal_id();
        let (chain_store, proposal_store) = store_with_genesis();
        proposal_store.insert(proposal.clone());
        let (executor, _registry) =
            executor_with_chain_params(chain_store.clone(), proposal_store.clone(), &proposal, 7);
        let payload = proposal.payload.clone();
        assert_eq!(
            executor.execute(&proposal, &payload, 10).unwrap_err(),
            ChainConfigError::InvalidPayloadBody {
                kind: PayloadKind::CHAIN_PARAMS
            }
        );
        assert_eq!(
            proposal_store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Approved
        );
        assert!(chain_store.config(&chain()).unwrap().pending.is_empty());
    }

    #[test]
    fn registry_refuses_duplicate_and_reports_unknown() {
        let registry = Registry::new();
        let calls = Arc::new(AtomicU64::new(0));
        let applier = Arc::new(StubApplier {
            kind: PayloadKind::CHAIN_PARAMS,
            calls,
            fail: false,
            applies_at: 1,
        });
        registry.register(applier.clone()).unwrap();
        assert_eq!(
            registry.register(applier).unwrap_err(),
            PayloadApplierRegistryError::DuplicateKind {
                kind: PayloadKind::CHAIN_PARAMS
            }
        );
        assert!(matches!(
            registry.applier(PayloadKind(0x0100)),
            Err(ChainConfigError::UnknownPayloadKind {
                kind: PayloadKind(0x0100)
            })
        ));
    }

    #[test]
    fn cross_chain_params_migration_routes_through_destination_executor() {
        let destination = ChainId::new(octo_ident::CIPHEROCTO_TESTNET).unwrap();
        let source = chain();
        let source_genesis = ChainGenesis {
            chain_id: source.clone(),
            genesis_epoch: 1,
            params: params(),
            amendment_authority: AmendmentAuthority {
                authority_did: authority(9).1,
                governance_model: GovernanceModelId::DAO,
            },
        };
        let mut destination_params = params();
        destination_params.blocks_per_epoch = 20;
        let destination_genesis = ChainGenesis {
            chain_id: destination.clone(),
            genesis_epoch: 1,
            params: destination_params.clone(),
            amendment_authority: AmendmentAuthority {
                authority_did: authority(7).1,
                governance_model: GovernanceModelId::DAO,
            },
        };
        let store = Arc::new(ChainConfigStore::new());
        store
            .bind_genesis(source_genesis.clone(), &snapshot())
            .unwrap();
        store
            .bind_genesis(destination_genesis.clone(), &snapshot())
            .unwrap();

        // The proposal lives on the destination and carries the source chain's
        // params as its canonical body; its authorization is the destination's.
        let migrated = source_genesis.params.clone();
        let proposal_payload = ProposalPayload {
            kind: PayloadKind::CHAIN_PARAMS,
            body: octo_ident::encode_chain_params_dcs(&migrated),
        };
        let proposal = build_proposal(
            destination.clone(),
            proposal_payload.clone(),
            ProposalState::Approved,
            6_000,
            5_000,
            6_000,
            0,
        );
        let proposal_store = Arc::new(InMemoryProposalStore::new());
        proposal_store.insert(proposal.clone());
        let proposals_trait: Arc<dyn ProposalStore> = proposal_store.clone();
        let source_trait: Arc<dyn ProposalSource> =
            Arc::new(ProposalStoreSource::new(proposals_trait.clone()));
        let applier = ChainParamsApplier::new(
            destination.clone(),
            store.clone(),
            source_trait,
            authorization_for(&proposal, 7, &migrated),
            snapshot(),
        );
        let registry = Arc::new(Registry::new());
        registry.register(Arc::new(applier)).unwrap();
        let executor = GovernanceProposalExecutor::new(proposals_trait, registry);

        let applied = executor.execute(&proposal, &proposal_payload, 10).unwrap();
        assert_eq!(applied.applies_at_epoch, 13);
        assert_eq!(
            proposal_store.get(&proposal.proposal_id).unwrap().state,
            ProposalState::Executed
        );
        let config = store.config(&destination).unwrap();
        assert_eq!(config.pending.len(), 1);
        assert_eq!(config.pending[0].params, migrated);
        assert_eq!(config.active, destination_params);
        // The source chain is untouched by the destination's amendment.
        assert_eq!(store.config(&source).unwrap().active, source_genesis.params);
        assert!(store.config(&source).unwrap().pending.is_empty());

        // A destination chain with no genesis record refuses before the write.
        let unconfigured = ChainId::new("cipherocto-unconfigured").unwrap();
        let missing_proposal = build_proposal(
            unconfigured.clone(),
            proposal_payload,
            ProposalState::Approved,
            6_000,
            5_000,
            6_000,
            0,
        );
        let missing_store = Arc::new(InMemoryProposalStore::new());
        missing_store.insert(missing_proposal.clone());
        let missing_trait: Arc<dyn ProposalStore> = missing_store.clone();
        let missing_source: Arc<dyn ProposalSource> =
            Arc::new(ProposalStoreSource::new(missing_trait.clone()));
        let missing_applier = ChainParamsApplier::new(
            unconfigured.clone(),
            store.clone(),
            missing_source,
            authorization_for(&missing_proposal, 7, &migrated),
            snapshot(),
        );
        let missing_registry = Arc::new(Registry::new());
        missing_registry
            .register(Arc::new(missing_applier))
            .unwrap();
        let missing_executor = GovernanceProposalExecutor::new(missing_trait, missing_registry);
        assert_eq!(
            missing_executor
                .execute(&missing_proposal, &missing_proposal.payload, 10)
                .unwrap_err(),
            ChainConfigError::UnconfiguredChain {
                chain: unconfigured
            }
        );
        assert_eq!(
            missing_store
                .get(&missing_proposal.proposal_id)
                .unwrap()
                .state,
            ProposalState::Approved
        );
    }
}
