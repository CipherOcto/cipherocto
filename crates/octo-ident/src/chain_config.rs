//! The stateful chain-configuration store (RFC-0985 §C2, §C3, §C11).
//!
//! A [`ChainConfigStore`] holds, per [`ChainId`], the bound [`ChainGenesis`],
//! the active [`ChainParams`] and the ordered pending amendments (at most two),
//! plus the high-water epoch at which the configuration was last resolved
//! (§C3.1.1). It is `Send + Sync` and serializes amendments and boundary reads
//! with a single lock, so an amendment write is one serialized operation
//! (§C2) and a boundary read never observes a partial state (§C3.3).
//!
//! ## Proposal boundary (§C2.2.1)
//!
//! The store does not own governance state. The `Approved`-proposal
//! precondition reads through the [`ProposalSource`] trait passed to
//! [`ChainConfigStore::amend_params`]; the governance crate supplies the
//! implementation. The adapter is responsible for recomputing the proposal's
//! derived identity over its stored fields and reporting it in
//! [`ProposalRecord::derived_proposal_id`]; the store checks the fields the
//! RFC names (chain, id against derivation, payload and `Approved` state).
//!
//! ## Epoch source (§C3.3)
//!
//! The boundary takes an epoch index supplied by the caller, which the
//! deployment reads from `octo_time::epoch::ChainEpochSource` (finalized block
//! height divided by `blocks_per_epoch`). This module never reads a wall
//! clock.

use std::collections::HashMap;

use parking_lot::RwLock;

use crate::chain::{
    amendment_context, chain_params_amendment_purpose, ChainConfig, ChainConfigError, ChainGenesis,
    ChainId, ChainParams, ParamsValidationContext, ParamsViolation, PendingAmendment,
    ProposalPayload,
};
use crate::derived_identity::{
    echo_names_this_key, register_proof_purpose, resolve_actor, IdentityProof,
};
use crate::registry::DidDocument;
use crate::retention::EpochRetentionPolicySnapshot;
use thiserror::Error;

/// Why a proposal lookup record was supplied to the params write path
/// (RFC-0985 §C2.2.1).
///
/// The fields are the ones §C2.2.1 checks: the chain the proposal names, its
/// stored identity, the identity re-derived over its stored fields, its
/// payload, and whether it is in `ProposalState::Approved`. Governance owns
/// the proposal type; this is the identity-substrate view of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposalRecord {
    /// The chain the proposal names.
    pub chain_id: ChainId,
    /// The stored proposal identity.
    pub proposal_id: [u8; 32],
    /// `proposal_id` re-derived over the proposal's stored fields.
    pub derived_proposal_id: [u8; 32],
    /// The payload the stored proposal carries.
    pub payload: ProposalPayload,
    /// Whether the stored proposal is in `ProposalState::Approved`.
    pub approved: bool,
}

/// A read-only source of stored proposals for the params write path
/// (RFC-0985 §C2.2.1).
///
/// Kept as a trait so the configuration store does not own governance state.
/// The lookup is by derived proposal identity; the record carries the chain
/// and payload so the store can enforce §C2.2.1's checks itself.
pub trait ProposalSource: Send + Sync {
    /// Look up a stored proposal by its identity.
    fn lookup(&self, proposal_id: &[u8; 32]) -> Option<ProposalRecord>;
}

/// The root-key authorization a params amendment carries (RFC-0985 §C2.1).
///
/// The proof is made by the **root** key of the stored
/// `AmendmentAuthority::authority_did`, over
/// [`amendment_context`](crate::chain::amendment_context). It is verified at
/// the write; this value carries no stored permission of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmendmentAuthorization {
    /// The authority DID the caller claims. Compared for exact string
    /// equality against the genesis-fixed `AmendmentAuthority::authority_did`.
    pub authority_did: String,
    /// The authority's DID document, whose root key is the key the proof must
    /// verify against.
    pub authority_doc: DidDocument,
    /// The root key's proof over `amendment_context(chain, proposal_id,
    /// params)` under `chain_params_amendment_purpose()`.
    pub proof: IdentityProof,
}

/// One params amendment request (RFC-0985 §C2).
///
/// Carries the full input [`ChainConfigStore::amend_params`] reads, so the
/// operation is a pure function of this request and the stored state
/// (§Determinism 1).
pub struct ParamsAmendment<'a> {
    /// The chain to amend.
    pub chain: &'a ChainId,
    /// The proposal whose payload carries this amendment.
    pub proposal_id: &'a [u8; 32],
    /// The payload the caller says is covered by the proposal.
    pub payload: &'a ProposalPayload,
    /// The complete replacement params (whole-value replacement, §C1.1).
    pub params: ChainParams,
    /// The epoch in which the amendment was accepted.
    pub proposed_at_epoch: u64,
    /// The epoch at which the amendment is requested to become active.
    pub applies_at_epoch: u64,
    /// The root-key authorization over the amendment context.
    pub authorization: &'a AmendmentAuthorization,
    /// A frozen view of the retention-policy registry, taken before the call
    /// (RFC-0984 §R4).
    pub retention: &'a EpochRetentionPolicySnapshot,
}

/// Why a genesis binding was refused.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum GenesisBindError {
    /// A genesis is already bound for this chain. Genesis is a one-shot
    /// binding (RFC-0985 §C1.4); a second binding is refused rather than
    /// replacing the first.
    #[error("a genesis is already bound for chain {chain}")]
    AlreadyBound {
        /// The chain that already has a genesis binding.
        chain: ChainId,
    },
    /// The genesis params failed [`ChainGenesis::validate`].
    #[error("genesis params failed validation: {0}")]
    Invalid(ParamsViolation),
}

/// One chain's stored configuration.
#[derive(Clone)]
struct ChainState {
    genesis: ChainGenesis,
    active: ChainParams,
    pending: Vec<PendingAmendment>,
    /// Highest epoch at which the boundary has been resolved. Initialized at
    /// `genesis_epoch`: the chain begins there, and a read below it is a
    /// regression.
    highest_resolved_epoch: u64,
}

/// The stateful chain-configuration store (RFC-0985 §C2, §C3).
///
/// Thread-safe; all amendments and boundary reads are serialized under one
/// lock. An unconfigured chain refuses with
/// [`ChainConfigError::UnconfiguredChain`] (§C11).
pub struct ChainConfigStore {
    chains: RwLock<HashMap<ChainId, ChainState>>,
}

impl std::fmt::Debug for ChainConfigStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.chains.read();
        f.debug_struct("ChainConfigStore")
            .field("configured_chains", &guard.len())
            .finish()
    }
}

impl Default for ChainConfigStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ChainConfigStore {
    /// An empty store, with the RFC-0985 §C2.1 amendment purpose registered
    /// in the process-wide proof-purpose registry.
    ///
    /// The purpose registration is idempotent and matches RFC-0983's "a
    /// protocol registers its purpose at startup" convention; registering it
    /// here makes the store's write path usable without a separate startup
    /// call.
    #[must_use]
    pub fn new() -> Self {
        register_proof_purpose(chain_params_amendment_purpose());
        Self {
            chains: RwLock::new(HashMap::new()),
        }
    }

    /// Bind a chain's genesis (RFC-0985 §C1.4).
    ///
    /// Validates `genesis`'s params against `snapshot` before storing, and
    /// refuses a second binding for a chain that already has one. On success
    /// the active params are the genesis params and the pending list is empty.
    ///
    /// # Errors
    /// [`GenesisBindError::AlreadyBound`] when the chain already has a
    /// genesis; [`GenesisBindError::Invalid`] when `ChainGenesis::validate`
    /// refuses the params.
    pub fn bind_genesis(
        &self,
        genesis: ChainGenesis,
        snapshot: &EpochRetentionPolicySnapshot,
    ) -> Result<(), GenesisBindError> {
        let mut guard = self.chains.write();
        if guard.contains_key(&genesis.chain_id) {
            return Err(GenesisBindError::AlreadyBound {
                chain: genesis.chain_id.clone(),
            });
        }
        genesis
            .validate(snapshot)
            .map_err(GenesisBindError::Invalid)?;
        let high_water = genesis.genesis_epoch;
        let active = genesis.params.clone();
        guard.insert(
            genesis.chain_id.clone(),
            ChainState {
                genesis,
                active,
                pending: Vec::new(),
                highest_resolved_epoch: high_water,
            },
        );
        Ok(())
    }

    /// The bound genesis for `chain`, if any.
    #[must_use]
    pub fn genesis(&self, chain: &ChainId) -> Option<ChainGenesis> {
        self.chains.read().get(chain).map(|s| s.genesis.clone())
    }

    /// The stored configuration for `chain` without advancing the boundary.
    ///
    /// # Errors
    /// [`ChainConfigError::UnconfiguredChain`] when no genesis binds `chain`.
    pub fn config(&self, chain: &ChainId) -> Result<ChainConfig, ChainConfigError> {
        let guard = self.chains.read();
        let state = guard
            .get(chain)
            .ok_or_else(|| ChainConfigError::UnconfiguredChain {
                chain: chain.clone(),
            })?;
        Ok(ChainConfig {
            active: state.active.clone(),
            pending: state.pending.clone(),
        })
    }

    /// Resolve the active configuration at `epoch` (RFC-0985 §C3.1, §C3.2.4,
    /// §C3.3, §Determinism 6).
    ///
    /// Applies every pending entry with `applies_at_epoch <= epoch` in
    /// ascending order, starting from the stored active params, prunes the
    /// applied entries, and records `epoch` as the new high water. A read is a
    /// pure function of the stored state and `epoch`: the pending list is
    /// ordered ascending by `applies_at_epoch` and holds at most one entry per
    /// epoch, so arrival order never matters.
    ///
    /// # Regression fence (§C3.1.1)
    /// An observed `epoch` below the highest epoch already resolved is refused
    /// with [`ChainConfigError::EpochRegression`] rather than rewinding or
    /// re-applying a pruned entry.
    ///
    /// # Errors
    /// [`ChainConfigError::UnconfiguredChain`] when no genesis binds `chain`;
    /// [`ChainConfigError::EpochRegression`] on a regressed epoch.
    pub fn resolve_active(
        &self,
        chain: &ChainId,
        epoch: u64,
    ) -> Result<ChainConfig, ChainConfigError> {
        let mut guard = self.chains.write();
        let state = guard
            .get_mut(chain)
            .ok_or_else(|| ChainConfigError::UnconfiguredChain {
                chain: chain.clone(),
            })?;
        if epoch < state.highest_resolved_epoch {
            return Err(ChainConfigError::EpochRegression {
                observed: epoch,
                highest: state.highest_resolved_epoch,
            });
        }
        let mut remaining = Vec::with_capacity(state.pending.len());
        for entry in state.pending.drain(..) {
            if entry.applies_at_epoch <= epoch {
                state.active = entry.params;
            } else {
                remaining.push(entry);
            }
        }
        state.pending = remaining;
        state.highest_resolved_epoch = epoch;
        Ok(ChainConfig {
            active: state.active.clone(),
            pending: state.pending.clone(),
        })
    }

    /// Explicit alias for [`Self::resolve_active`] (RFC-0985 §C3.1).
    ///
    /// # Errors
    /// As [`Self::resolve_active`].
    pub fn advance(&self, chain: &ChainId, epoch: u64) -> Result<ChainConfig, ChainConfigError> {
        self.resolve_active(chain, epoch)
    }

    /// The highest epoch at which `chain`'s configuration was resolved, if the
    /// chain is configured.
    #[must_use]
    pub fn highest_resolved_epoch(&self, chain: &ChainId) -> Option<u64> {
        self.chains
            .read()
            .get(chain)
            .map(|state| state.highest_resolved_epoch)
    }

    /// Amend a chain's params (RFC-0985 §C2, §C3.1, §C3.2).
    ///
    /// One serialized operation with the checks in this fixed order:
    ///
    /// 1. unconfigured chain → [`ChainConfigError::UnconfiguredChain`];
    /// 2. caller authority DID differs from the stored genesis authority
    ///    (exact comparison) → [`ChainConfigError::InvalidAuthority`];
    /// 3. the root-key proof over
    ///    [`amendment_context(chain, proposal_id, params)`](amendment_context)
    ///    does not verify → [`ChainConfigError::ProofRejected`] (§C2.5: the
    ///    current `IdentityProof` carries no separable chain binding, so a
    ///    proof made for another chain is a verification failure here);
    /// 4. the replacement params fail [`ChainParams::validate`] →
    ///    [`ChainConfigError::Invalid`];
    /// 5. the proposal preconditions of §C2.2.1: lookup through `proposals`;
    ///    a missing record or a non-`Approved` record →
    ///    [`ChainConfigError::NoApprovedProposal`]; a chain mismatch →
    ///    [`ChainConfigError::ChainMismatch`]; an identity/derivation or
    ///    payload mismatch → [`ChainConfigError::PayloadNotCovered`];
    /// 6. `applies_at_epoch < proposed_at_epoch + active delay` →
    ///    [`ChainConfigError::DelayNotElapsed`];
    /// 7. a second entry for `applies_at_epoch` or a third pending entry →
    ///    [`ChainConfigError::AmendmentConflict`].
    ///
    /// On success the entry is inserted in ascending `applies_at_epoch` order
    /// and the active params are **not** changed (§C2.3). The pending entry is
    /// the proposal's record; replay protection is the proposal's terminal
    /// `Executed` state, not the pending entry (§C2.2.2).
    ///
    /// # Errors
    /// As enumerated above.
    pub fn amend_params(
        &self,
        proposals: &dyn ProposalSource,
        request: &ParamsAmendment<'_>,
    ) -> Result<PendingAmendment, ChainConfigError> {
        let mut guard = self.chains.write();
        let state =
            guard
                .get_mut(request.chain)
                .ok_or_else(|| ChainConfigError::UnconfiguredChain {
                    chain: request.chain.clone(),
                })?;

        // (b) The caller's authority must match the value fixed at genesis,
        // compared exactly as strings.
        if state.genesis.amendment_authority.authority_did != request.authorization.authority_did {
            return Err(ChainConfigError::InvalidAuthority);
        }

        // (c) The root-key proof must verify over the amendment context against
        // the authority's DID document root key. A document whose root key does
        // not name the stored authority is refused as a proof failure.
        let authority_did = &state.genesis.amendment_authority.authority_did;
        if request.authorization.authority_doc.revoked
            || !echo_names_this_key(
                authority_did,
                &request.authorization.authority_doc.public_key,
            )
        {
            return Err(ChainConfigError::ProofRejected);
        }
        let context = amendment_context(request.chain, request.proposal_id, &request.params);
        resolve_actor(
            request.authorization.authority_doc.public_key,
            &chain_params_amendment_purpose(),
            &context,
            &request.authorization.proof,
        )
        .map_err(|_| ChainConfigError::ProofRejected)?;

        // (d) Whole-value params validation against the stored genesis context.
        let validation = ParamsValidationContext {
            genesis_epoch: state.genesis.genesis_epoch,
            authority: &state.genesis.amendment_authority,
            retention_registry: request.retention,
        };
        request
            .params
            .validate(&validation)
            .map_err(ChainConfigError::Invalid)?;

        // (e) The write requires an Approved proposal carrying this exact
        // payload under the derived identity of §C4.1.
        let record = proposals
            .lookup(request.proposal_id)
            .ok_or(ChainConfigError::NoApprovedProposal)?;
        if record.chain_id != *request.chain {
            return Err(ChainConfigError::ChainMismatch);
        }
        if record.proposal_id != *request.proposal_id
            || record.derived_proposal_id != record.proposal_id
            || record.payload != *request.payload
        {
            return Err(ChainConfigError::PayloadNotCovered);
        }
        if !record.approved {
            return Err(ChainConfigError::NoApprovedProposal);
        }

        // (f) The boundary must be at least `proposed_at_epoch + delay`, using
        // the active params' delay (RFC-0985 §C3.1, §Determinism 1).
        let earliest = request
            .proposed_at_epoch
            .saturating_add(state.active.amendment_delay_epochs);
        if request.applies_at_epoch < earliest {
            return Err(ChainConfigError::DelayNotElapsed {
                earliest,
                requested: request.applies_at_epoch,
            });
        }

        // (g) At most one pending entry per applies_at_epoch and at most two
        // entries overall; no fold and no acceptance-order sort (§C3.2).
        if state.pending.len() >= 2
            || state
                .pending
                .iter()
                .any(|entry| entry.applies_at_epoch == request.applies_at_epoch)
        {
            return Err(ChainConfigError::AmendmentConflict {
                epoch: request.applies_at_epoch,
            });
        }

        let pending = PendingAmendment {
            params: request.params.clone(),
            proposed_at_epoch: request.proposed_at_epoch,
            applies_at_epoch: request.applies_at_epoch,
            proposal_id: *request.proposal_id,
        };
        state.pending.push(pending.clone());
        state.pending.sort_by_key(|entry| entry.applies_at_epoch);
        Ok(pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;

    use crate::chain::{
        AmendmentAuthority, ChainParams, MissionBounds, ParamsViolation, PayloadKind,
    };
    use crate::derived_identity::{register_proof_purpose, IdentityProof, ProofContext};
    use crate::did_forms::canonical_did_from_key;
    use crate::retention::{BindingRegime, EpochRetentionPolicyId, EpochRetentionPolicyRegistry};
    use crate::test_signing::{install, proof_over, sample_public_key};
    use crate::GovernanceModelId;
    use crate::{document_write_context, document_write_purpose};

    const AUTHORITY_SEED: u8 = 7;
    const OTHER_SEED: u8 = 9;

    fn snapshot() -> EpochRetentionPolicySnapshot {
        EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new())
    }

    fn authority_pubkey() -> [u8; 32] {
        sample_public_key(AUTHORITY_SEED)
    }

    fn authority_did() -> String {
        canonical_did_from_key(&authority_pubkey())
            .as_str()
            .to_string()
    }

    fn authority_doc() -> DidDocument {
        DidDocument {
            public_key: authority_pubkey(),
            ..Default::default()
        }
    }

    fn authority() -> AmendmentAuthority {
        AmendmentAuthority {
            authority_did: authority_did(),
            governance_model: GovernanceModelId::DAO,
        }
    }

    fn chain(id: &str) -> ChainId {
        ChainId::new(id).unwrap()
    }

    fn params() -> ChainParams {
        ChainParams {
            retention_regime: BindingRegime::DocumentNamed,
            retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            retention_scope_policy: BTreeMap::new(),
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

    fn genesis(chain_id: &str) -> ChainGenesis {
        ChainGenesis {
            chain_id: chain(chain_id),
            genesis_epoch: 1,
            params: params(),
            amendment_authority: authority(),
        }
    }

    fn store_with(chain_id: &str) -> ChainConfigStore {
        install();
        let store = ChainConfigStore::new();
        store
            .bind_genesis(genesis(chain_id), &snapshot())
            .expect("valid genesis binds");
        store
    }

    fn payload(tag: u8) -> ProposalPayload {
        ProposalPayload {
            kind: PayloadKind::CHAIN_PARAMS,
            body: vec![tag],
        }
    }

    struct RecordSource {
        record: Option<ProposalRecord>,
    }

    impl ProposalSource for RecordSource {
        fn lookup(&self, proposal_id: &[u8; 32]) -> Option<ProposalRecord> {
            self.record
                .clone()
                .filter(|record| record.proposal_id == *proposal_id)
        }
    }

    fn approved_record(
        chain_id: &ChainId,
        proposal_id: [u8; 32],
        payload: &ProposalPayload,
    ) -> ProposalRecord {
        ProposalRecord {
            chain_id: chain_id.clone(),
            proposal_id,
            derived_proposal_id: proposal_id,
            payload: payload.clone(),
            approved: true,
        }
    }

    fn proof_for(
        seed: u8,
        chain_id: &ChainId,
        proposal_id: &[u8; 32],
        params: &ChainParams,
    ) -> IdentityProof {
        install();
        register_proof_purpose(chain_params_amendment_purpose());
        let context = amendment_context(chain_id, proposal_id, params);
        proof_over(seed, &chain_params_amendment_purpose(), &context)
    }

    fn authorization_for(
        seed: u8,
        chain_id: &ChainId,
        proposal_id: &[u8; 32],
        params: &ChainParams,
    ) -> AmendmentAuthorization {
        AmendmentAuthorization {
            authority_did: authority_did(),
            authority_doc: DidDocument {
                public_key: sample_public_key(seed),
                ..Default::default()
            },
            proof: proof_for(seed, chain_id, proposal_id, params),
        }
    }

    fn amendment<'a>(
        chain_id: &'a ChainId,
        proposal_id: &'a [u8; 32],
        payload: &'a ProposalPayload,
        replacement: ChainParams,
        applies_at_epoch: u64,
        authorization: &'a AmendmentAuthorization,
        retention: &'a EpochRetentionPolicySnapshot,
    ) -> ParamsAmendment<'a> {
        ParamsAmendment {
            chain: chain_id,
            proposal_id,
            payload,
            params: replacement,
            proposed_at_epoch: 10,
            applies_at_epoch,
            authorization,
            retention,
        }
    }

    #[test]
    fn c11_unconfigured_chain_refuses_config_and_amendment() {
        let store = ChainConfigStore::new();
        let c = chain("cipherocto-mainnet");
        assert_eq!(
            store.config(&c),
            Err(ChainConfigError::UnconfiguredChain { chain: c.clone() })
        );
        assert!(store.genesis(&c).is_none());

        let pid = [0x11; 32];
        let p = payload(1);
        let replacement = params();
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        let snap = snapshot();
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::UnconfiguredChain { chain: c })
        );
        assert_eq!(
            store.resolve_active(&chain("cipherocto-mainnet"), 1),
            Err(ChainConfigError::UnconfiguredChain {
                chain: chain("cipherocto-mainnet")
            })
        );
    }

    #[test]
    fn genesis_binds_once_and_validates_before_storing() {
        let store = ChainConfigStore::new();
        let c = chain("cipherocto-mainnet");
        let snap = snapshot();
        store
            .bind_genesis(genesis("cipherocto-mainnet"), &snap)
            .unwrap();
        assert_eq!(store.genesis(&c), Some(genesis("cipherocto-mainnet")));

        let err = store
            .bind_genesis(genesis("cipherocto-mainnet"), &snap)
            .unwrap_err();
        assert_eq!(err, GenesisBindError::AlreadyBound { chain: c });

        // An invalid genesis (zero delay) is refused before storage.
        let mut bad = genesis("partner-mainnet");
        bad.params.amendment_delay_epochs = 0;
        let err = store.bind_genesis(bad, &snap).unwrap_err();
        assert_eq!(
            err,
            GenesisBindError::Invalid(ParamsViolation::ZeroAmendmentDelay)
        );
        assert!(store.genesis(&chain("partner-mainnet")).is_none());
    }

    #[test]
    fn c2_1_authority_mismatch_is_refused() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x21; 32];
        let p = payload(1);
        let replacement = params();
        let snap = snapshot();
        let mut auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        auth.authority_did = "did:octo:not-the-authority".to_string();
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::InvalidAuthority)
        );
    }

    #[test]
    fn c2_2_context_binds_chain_proposal_and_params() {
        let store = store_with("cipherocto-mainnet");
        // A second chain whose genesis names the same authority DID can exist,
        // so chain binding is tested by the proof context rather than by a
        // missing chain.
        let c1 = chain("cipherocto-mainnet");
        let c2 = chain("partner-mainnet");
        let mut g2 = genesis("partner-mainnet");
        g2.amendment_authority = authority();
        let snap = snapshot();
        store.bind_genesis(g2, &snap).unwrap();

        let pid = [0x31; 32];
        let p = payload(1);
        let replacement = params();
        let source = RecordSource {
            record: Some(approved_record(&c1, pid, &p)),
        };

        // Proof over chain c1 cannot amend chain c2.
        let auth_c1 = authorization_for(AUTHORITY_SEED, &c1, &pid, &replacement);
        let req = amendment(&c2, &pid, &p, replacement.clone(), 13, &auth_c1, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ProofRejected)
        );

        // Context digests differ when any of chain, proposal, or params changes.
        let base = amendment_context(&c1, &pid, &replacement);
        let other_chain = amendment_context(&c2, &pid, &replacement);
        let other_proposal = amendment_context(&c1, &[0x32; 32], &replacement);
        let mut other_params = replacement.clone();
        other_params.blocks_per_epoch += 1;
        let other_params_ctx = amendment_context(&c1, &pid, &other_params);
        assert_ne!(base.digest(), other_chain.digest());
        assert_ne!(base.digest(), other_proposal.digest());
        assert_ne!(base.digest(), other_params_ctx.digest());

        // Proof bound to a different proposal or replacement params fails.
        let auth = authorization_for(AUTHORITY_SEED, &c1, &pid, &replacement);
        let other_pid = [0x32; 32];
        let source_other = RecordSource {
            record: Some(approved_record(&c1, other_pid, &p)),
        };
        let req = amendment(&c1, &other_pid, &p, replacement.clone(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source_other, &req),
            Err(ChainConfigError::ProofRejected)
        );

        let mut changed = replacement.clone();
        changed.amendment_delay_epochs += 1;
        let req = amendment(&c1, &pid, &p, changed, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ProofRejected)
        );
    }

    #[test]
    fn c2_1_wrong_root_key_is_refused() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x41; 32];
        let p = payload(1);
        let replacement = params();
        let snap = snapshot();
        // authority_did claims the authority, but the document carries another
        // key (and the proof is over another key).
        let mut auth = authorization_for(OTHER_SEED, &c, &pid, &replacement);
        auth.authority_doc.public_key = sample_public_key(OTHER_SEED);
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ProofRejected)
        );
    }

    #[test]
    fn c2_2_1_no_approved_proposal_and_mismatch_refusals() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x51; 32];
        let p = payload(1);
        let replacement = params();
        let snap = snapshot();
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);

        // No stored proposal at all.
        let empty = RecordSource { record: None };
        let req = amendment(&c, &pid, &p, replacement.clone(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&empty, &req),
            Err(ChainConfigError::NoApprovedProposal)
        );

        // A proposal that is not Approved.
        let mut not_approved = approved_record(&c, pid, &p);
        not_approved.approved = false;
        let source = RecordSource {
            record: Some(not_approved),
        };
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::NoApprovedProposal)
        );

        // Proposal names another chain.
        let other_chain = chain("partner-mainnet");
        let source = RecordSource {
            record: Some(approved_record(&other_chain, pid, &p)),
        };
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ChainMismatch)
        );

        // Stored id disagrees with its derivation.
        let mut bad_derivation = approved_record(&c, pid, &p);
        bad_derivation.derived_proposal_id = [0x99; 32];
        let source = RecordSource {
            record: Some(bad_derivation),
        };
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::PayloadNotCovered)
        );

        // Stored payload differs from the supplied payload.
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &payload(9))),
        };
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::PayloadNotCovered)
        );
    }

    #[test]
    fn c1_2_invalid_replacement_is_refused() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x61; 32];
        let p = payload(1);
        let mut replacement = params();
        replacement.amendment_delay_epochs = 0;
        let snap = snapshot();
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::Invalid(
                ParamsViolation::ZeroAmendmentDelay
            ))
        );
    }

    #[test]
    fn c3_1_delay_must_elapse() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x71; 32];
        let p = payload(1);
        let replacement = params();
        let snap = snapshot();
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        // proposed_at = 10, delay = 3 -> earliest = 13.
        let req = amendment(&c, &pid, &p, replacement.clone(), 12, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::DelayNotElapsed {
                earliest: 13,
                requested: 12
            })
        );
        // Exactly at the earliest boundary succeeds.
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert!(store.amend_params(&source, &req).is_ok());
    }

    #[test]
    fn c3_2_conflicts_ordering_and_prune_boundary() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let p = payload(1);
        let snap = snapshot();

        // Three distinct proposals/epochs. Insert out of ascending order to
        // prove the pending list is sorted by applies_at_epoch, not arrival.
        let mut ids = [[0u8; 32]; 3];
        for (i, id) in ids.iter_mut().enumerate() {
            id[0] = 0x80 + i as u8;
        }
        let mut auths = Vec::new();
        for id in &ids {
            auths.push(authorization_for(AUTHORITY_SEED, &c, id, &params()));
        }
        let records: Vec<ProposalRecord> =
            ids.iter().map(|id| approved_record(&c, *id, &p)).collect();
        struct MultiSource(Vec<ProposalRecord>);
        impl ProposalSource for MultiSource {
            fn lookup(&self, proposal_id: &[u8; 32]) -> Option<ProposalRecord> {
                self.0
                    .iter()
                    .find(|r| r.proposal_id == *proposal_id)
                    .cloned()
            }
        }
        let source = MultiSource(records);

        // A second entry for the same epoch is refused.
        let first = amendment(&c, &ids[0], &p, params(), 20, &auths[0], &snap);
        assert!(store.amend_params(&source, &first).is_ok());
        let same_epoch = amendment(&c, &ids[1], &p, params(), 20, &auths[1], &snap);
        assert_eq!(
            store.amend_params(&source, &same_epoch),
            Err(ChainConfigError::AmendmentConflict { epoch: 20 })
        );

        // Insert an earlier boundary after a later one: list stays ascending.
        let second = amendment(&c, &ids[1], &p, params(), 15, &auths[1], &snap);
        store.amend_params(&source, &second).unwrap();
        let config = store.config(&c).unwrap();
        assert_eq!(
            config
                .pending
                .iter()
                .map(|entry| entry.applies_at_epoch)
                .collect::<Vec<_>>(),
            vec![15, 20]
        );

        // The third pending entry is refused with the epoch it asked for.
        let third = amendment(&c, &ids[2], &p, params(), 25, &auths[2], &snap);
        assert_eq!(
            store.amend_params(&source, &third),
            Err(ChainConfigError::AmendmentConflict { epoch: 25 })
        );

        // Active params do not change before the boundary (§C2.3).
        let before = store.config(&c).unwrap().active;
        assert_eq!(before, params());

        // A read at 14 applies nothing and prunes nothing.
        let at14 = store.resolve_active(&c, 14).unwrap();
        assert_eq!(at14.active, params());
        assert_eq!(at14.pending.len(), 2);

        // A read at 15 applies the 15 entry and prunes only it.
        let at15 = store.advance(&c, 15).unwrap();
        assert_eq!(at15.pending.len(), 1);
        assert_eq!(at15.pending[0].applies_at_epoch, 20);

        // A read at 20 applies the last entry and prunes it.
        let at20 = store.resolve_active(&c, 20).unwrap();
        assert!(at20.pending.is_empty());
        assert_eq!(at20.active, params());
    }

    #[test]
    fn c3_2_4_applied_entry_becomes_active_only_at_its_boundary() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0x91; 32];
        let p = payload(1);
        let snap = snapshot();
        let mut replacement = params();
        replacement.blocks_per_epoch = 42;
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement.clone(), 13, &auth, &snap);
        let pending = store.amend_params(&source, &req).unwrap();
        assert_eq!(pending.applies_at_epoch, 13);
        assert_eq!(pending.proposal_id, pid);

        // Before the boundary: active unchanged, pending present.
        let at12 = store.resolve_active(&c, 12).unwrap();
        assert_eq!(at12.active, params());
        assert_eq!(at12.pending.len(), 1);

        // At the boundary: applied and pruned.
        let at13 = store.resolve_active(&c, 13).unwrap();
        assert_eq!(at13.active, replacement);
        assert!(at13.pending.is_empty());
    }

    #[test]
    fn c3_1_1_regression_fence_refuses_and_never_reapplies() {
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0xA1; 32];
        let p = payload(1);
        let snap = snapshot();
        let mut replacement = params();
        replacement.blocks_per_epoch = 77;
        let auth = authorization_for(AUTHORITY_SEED, &c, &pid, &replacement);
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement.clone(), 13, &auth, &snap);
        store.amend_params(&source, &req).unwrap();

        // High water starts at genesis_epoch = 1.
        assert_eq!(store.highest_resolved_epoch(&c), Some(1));
        // Reading below the genesis boundary is a regression.
        assert_eq!(
            store.resolve_active(&c, 0),
            Err(ChainConfigError::EpochRegression {
                observed: 0,
                highest: 1
            })
        );

        let at13 = store.resolve_active(&c, 13).unwrap();
        assert_eq!(at13.active, replacement);

        // A lower epoch is refused, and the applied entry is never re-applied
        // or restored to pending.
        assert_eq!(
            store.resolve_active(&c, 12),
            Err(ChainConfigError::EpochRegression {
                observed: 12,
                highest: 13
            })
        );
        let still = store.resolve_active(&c, 13).unwrap();
        assert_eq!(still.active, replacement);
        assert!(still.pending.is_empty());
        assert_eq!(store.highest_resolved_epoch(&c), Some(13));
    }

    #[test]
    fn decode_chain_params_round_trips_and_rejects_malformed() {
        let encoded = crate::chain::encode_chain_params_dcs(&params());
        let decoded = crate::chain::decode_chain_params_dcs(&encoded).unwrap();
        assert_eq!(decoded, params());

        // Trailing byte is malformed.
        let mut trailing = encoded.clone();
        trailing.push(0);
        assert_eq!(
            crate::chain::decode_chain_params_dcs(&trailing),
            Err(crate::chain::ParamsDecodeError::Malformed)
        );
        // Empty input is malformed.
        assert_eq!(
            crate::chain::decode_chain_params_dcs(&[]),
            Err(crate::chain::ParamsDecodeError::Malformed)
        );
    }

    #[test]
    fn unrelated_document_write_context_does_not_verify() {
        // Sanity: the amendment purpose is its own domain, so a proof over a
        // DID document write context is rejected.
        install();
        let store = store_with("cipherocto-mainnet");
        let c = chain("cipherocto-mainnet");
        let pid = [0xB1; 32];
        let p = payload(1);
        let replacement = params();
        let snap = snapshot();
        let doc = DidDocument {
            public_key: authority_pubkey(),
            ..Default::default()
        };
        let wrong_context: ProofContext = document_write_context(&doc);
        let proof = proof_over(AUTHORITY_SEED, &document_write_purpose(), &wrong_context);
        let auth = AmendmentAuthorization {
            authority_did: authority_did(),
            authority_doc: authority_doc(),
            proof,
        };
        let source = RecordSource {
            record: Some(approved_record(&c, pid, &p)),
        };
        let req = amendment(&c, &pid, &p, replacement, 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ProofRejected)
        );
    }

    #[test]
    fn two_rfc_chains_hold_independent_configuration() {
        install();
        let store = ChainConfigStore::new();
        let snap = snapshot();
        let mainnet = chain(crate::CIPHEROCTO_MAINNET);
        let testnet = chain(crate::CIPHEROCTO_TESTNET);

        let scope_m = octo_scope::ScopeId::new(octo_scope::ScopeKind::IDENTITY, [0x11; 32]);
        let scope_t = octo_scope::ScopeId::new(octo_scope::ScopeKind::IDENTITY, [0x22; 32]);

        let mut mainnet_params = params();
        mainnet_params.blocks_per_epoch = 10;
        mainnet_params.amendment_delay_epochs = 3;
        mainnet_params
            .retention_scope_policy
            .insert(scope_m, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);

        let mut testnet_params = params();
        testnet_params.blocks_per_epoch = 20;
        testnet_params.amendment_delay_epochs = 5;
        testnet_params
            .retention_scope_policy
            .insert(scope_t, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);

        let mut g_mainnet = genesis(crate::CIPHEROCTO_MAINNET);
        g_mainnet.params = mainnet_params.clone();
        let mut g_testnet = genesis(crate::CIPHEROCTO_TESTNET);
        g_testnet.params = testnet_params.clone();
        store.bind_genesis(g_mainnet, &snap).unwrap();
        store.bind_genesis(g_testnet, &snap).unwrap();

        assert_eq!(store.config(&mainnet).unwrap().active, mainnet_params);
        assert_eq!(store.config(&testnet).unwrap().active, testnet_params);
        assert_eq!(store.genesis(&mainnet).unwrap().params, mainnet_params);
        assert_eq!(store.genesis(&testnet).unwrap().params, testnet_params);
        assert!(mainnet_params.retention_scope_policy.contains_key(&scope_m));
        assert!(!testnet_params.retention_scope_policy.contains_key(&scope_m));

        // Amend mainnet; testnet keeps its own active params and empty pending.
        let pid = [0x51; 32];
        let p = payload(1);
        let mut replacement = mainnet_params.clone();
        replacement.blocks_per_epoch = 11;
        let auth = authorization_for(AUTHORITY_SEED, &mainnet, &pid, &replacement);
        let source = RecordSource {
            record: Some(approved_record(&mainnet, pid, &p)),
        };
        let req = amendment(&mainnet, &pid, &p, replacement.clone(), 13, &auth, &snap);
        store.amend_params(&source, &req).unwrap();

        assert_eq!(store.config(&mainnet).unwrap().active, mainnet_params);
        assert_eq!(store.config(&mainnet).unwrap().pending.len(), 1);
        assert_eq!(store.config(&testnet).unwrap().active, testnet_params);
        assert!(store.config(&testnet).unwrap().pending.is_empty());

        // A proof bound to mainnet's context cannot amend testnet.
        let req = amendment(&testnet, &pid, &p, params(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source, &req),
            Err(ChainConfigError::ProofRejected)
        );

        // Resolving the mainnet boundary applies only mainnet's pending entry;
        // testnet's high-water epoch does not move.
        let resolved = store.resolve_active(&mainnet, 13).unwrap();
        assert_eq!(resolved.active, replacement);
        assert_eq!(store.config(&testnet).unwrap().active, testnet_params);
        assert_eq!(store.highest_resolved_epoch(&testnet), Some(1));
        assert_eq!(store.highest_resolved_epoch(&mainnet), Some(13));
    }

    #[test]
    fn cross_chain_migration_is_an_amendment_to_the_destination() {
        install();
        let store = ChainConfigStore::new();
        let snap = snapshot();
        let source = chain(crate::CIPHEROCTO_MAINNET);
        let destination = chain(crate::CIPHEROCTO_TESTNET);
        let third = chain("partner-mainnet");
        let unconfigured = chain("partner-othernet");

        // Source and destination have different genesis authorities; the whole
        // source params value is what the destination amendment carries.
        let mut g_source = genesis(crate::CIPHEROCTO_MAINNET);
        g_source.amendment_authority = AmendmentAuthority {
            authority_did: canonical_did_from_key(&sample_public_key(OTHER_SEED))
                .as_str()
                .to_string(),
            governance_model: GovernanceModelId::DAO,
        };
        g_source.params.blocks_per_epoch = 42;
        let g_destination = genesis(crate::CIPHEROCTO_TESTNET);
        let g_third = genesis("partner-mainnet");
        store.bind_genesis(g_source.clone(), &snap).unwrap();
        store.bind_genesis(g_destination.clone(), &snap).unwrap();
        store.bind_genesis(g_third.clone(), &snap).unwrap();

        let migrated = g_source.params.clone();
        let pid = [0x61; 32];
        let p = payload(1);
        let destination_record = RecordSource {
            record: Some(approved_record(&destination, pid, &p)),
        };
        let auth = authorization_for(AUTHORITY_SEED, &destination, &pid, &migrated);

        // The source chain's authority is not the destination's authority.
        let mut source_auth = auth.clone();
        source_auth.authority_did = g_source.amendment_authority.authority_did.clone();
        let req = amendment(
            &destination,
            &pid,
            &p,
            migrated.clone(),
            13,
            &source_auth,
            &snap,
        );
        assert_eq!(
            store.amend_params(&destination_record, &req),
            Err(ChainConfigError::InvalidAuthority)
        );

        // A proof over the source chain's context is refused at destination.
        let source_ctx_auth = authorization_for(AUTHORITY_SEED, &source, &pid, &migrated);
        let req = amendment(
            &destination,
            &pid,
            &p,
            migrated.clone(),
            13,
            &source_ctx_auth,
            &snap,
        );
        assert_eq!(
            store.amend_params(&destination_record, &req),
            Err(ChainConfigError::ProofRejected)
        );

        // A proposal naming the source chain is refused at destination.
        let source_named = RecordSource {
            record: Some(approved_record(&source, pid, &p)),
        };
        let req = amendment(&destination, &pid, &p, migrated.clone(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&source_named, &req),
            Err(ChainConfigError::ChainMismatch)
        );

        // A destination with no genesis record refuses.
        let req = amendment(&unconfigured, &pid, &p, migrated.clone(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&destination_record, &req),
            Err(ChainConfigError::UnconfiguredChain {
                chain: unconfigured.clone()
            })
        );

        // A boundary earlier than the destination's delay refuses.
        let req = amendment(&destination, &pid, &p, migrated.clone(), 12, &auth, &snap);
        assert_eq!(
            store.amend_params(&destination_record, &req),
            Err(ChainConfigError::DelayNotElapsed {
                earliest: 13,
                requested: 12
            })
        );

        // Success: the destination schedules the migrated params; the source
        // and the third chain are unchanged.
        let req = amendment(&destination, &pid, &p, migrated.clone(), 13, &auth, &snap);
        store.amend_params(&destination_record, &req).unwrap();
        assert_eq!(store.config(&destination).unwrap().pending.len(), 1);
        assert_eq!(
            store.config(&destination).unwrap().active,
            g_destination.params
        );
        assert_eq!(store.config(&source).unwrap().active, g_source.params);
        assert!(store.config(&source).unwrap().pending.is_empty());
        assert_eq!(store.config(&third).unwrap().active, g_third.params);
        assert!(store.config(&third).unwrap().pending.is_empty());

        // A second amendment for the same destination epoch conflicts.
        let req = amendment(&destination, &pid, &p, migrated.clone(), 13, &auth, &snap);
        assert_eq!(
            store.amend_params(&destination_record, &req),
            Err(ChainConfigError::AmendmentConflict { epoch: 13 })
        );

        // At the destination boundary only the destination changes.
        let resolved = store.resolve_active(&destination, 13).unwrap();
        assert_eq!(resolved.active, migrated);
        assert_eq!(store.config(&source).unwrap().active, g_source.params);
        assert_eq!(store.config(&third).unwrap().active, g_third.params);
    }
}
