//! `InMemoryDidRegistry` — test + single-process `DidRegistry` impl.
//!
//! Thread-safe via `parking_lot::RwLock<HashMap<[u8;32], DidDocument>>`.
//! Production deployments use `StoolapDidRegistry` in `quota-router-storage`
//! for persistence across restarts and multi-instance sharing.
//!
//! ## Layer discipline
//!
//! This crate is `octo-ident` (Layer B per
//! `docs/architecture/design-principles.md` §Layer A/B/C/D/E). The in-memory
//! impl is a test convenience; the production impl lives in
//! `quota-router-storage` (Layer B-adjacent).
//!
//! `parking_lot::RwLock` is a dev-dep only (production code uses
//! `StoolapDidRegistry`); see `Cargo.toml` for the rationale.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::RwLock;

use crate::chain::ChainId;
use crate::chain_config::ChainConfigStore;
use crate::registry::{
    enforce_epoch_rules, validate_document_write, DidDocument, DidRegistry, DidRegistryError,
    DocumentWriteAuthorization, RetainedEpochsSource, RetentionBoundary,
};
use crate::retention::{EpochRetentionPolicyRegistry, RetentionMarkRecord};

/// One persisted mark, keyed by the write's chain and canonical hash.
#[derive(Clone)]
struct MarkEntry {
    chain_id: ChainId,
    canonical_hash: [u8; 32],
    record: RetentionMarkRecord,
}

/// In-memory `DidRegistry` impl. Thread-safe.
///
/// `Send + Sync` via `Arc<RwLock<HashMap>>` pattern (the registry is
/// typically wrapped in `Arc` at consumer boundaries).
///
/// ## Retention policy wiring (RFC-0984, RFC-0985)
///
/// The write boundary resolves the document's retention policy through the
/// chain's bound [`ChainConfigStore`] and admits it through
/// [`RetentionBoundary`]. An unconfigured chain refuses writes; there is no
/// code-level default genesis or default regime. Inject wiring through the
/// builder methods ([`Self::with_chain_config`], [`Self::with_policies`],
/// [`Self::with_epoch_source`], [`Self::with_retained_epochs`]).
pub struct InMemoryDidRegistry {
    /// Maps canonical 32-byte DID hash → `DidDocument`. Revoked DIDs
    /// remain in the map with `revoked: true` (so re-register fails
    /// per `DidRegistry::register` semantics).
    inner: RwLock<HashMap<[u8; 32], DidDocument>>,
    /// Marks returned by `EpochAdmission::AdmittedWithMark`, stored beside
    /// the document row and outside `document_body` (RFC-0984 §R6).
    marks: RwLock<Vec<MarkEntry>>,
    /// The shared retention-policy boundary wiring.
    boundary: Arc<RetentionBoundary>,
}

impl Default for InMemoryDidRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for InMemoryDidRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.inner.read();
        f.debug_struct("InMemoryDidRegistry")
            .field("count", &guard.len())
            .field("marks", &self.marks.read().len())
            .finish_non_exhaustive()
    }
}

impl InMemoryDidRegistry {
    /// A registry with the default retention boundary (four canonical
    /// policies, an empty unconfigured chain-config store, no injected epoch
    /// source and no retained epochs).
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(HashMap::new()),
            marks: RwLock::new(Vec::new()),
            boundary: Arc::new(RetentionBoundary::new()),
        }
    }

    /// Replace the retention boundary wiring.
    #[must_use]
    pub fn with_retention_boundary(&self, boundary: Arc<RetentionBoundary>) -> Self {
        Self {
            inner: RwLock::new(self.inner.read().clone()),
            marks: RwLock::new(self.marks.read().clone()),
            boundary,
        }
    }

    /// Share `chain_config` as the chain-configuration store the write
    /// boundary resolves active params through (RFC-0985 §C2, §C11).
    #[must_use]
    pub fn with_chain_config(&self, chain_config: Arc<ChainConfigStore>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_chain_config(chain_config)))
    }

    /// Replace the retention-policy registry (RFC-0984 §R4), e.g. to register
    /// an extension-range policy for tests.
    #[must_use]
    pub fn with_policies(&self, policies: Arc<EpochRetentionPolicyRegistry>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_policies(policies)))
    }

    /// Inject the epoch source whose epoch index selects the active chain
    /// params (RFC-0985 §Determinism 2; `octo_time::epoch::ChainEpochSource`).
    #[must_use]
    pub fn with_epoch_source(&self, epoch_source: Arc<dyn octo_time::clock::EpochSource>) -> Self {
        self.with_retention_boundary(Arc::new(self.boundary.with_epoch_source(epoch_source)))
    }

    /// Inject the retained-epochs provider (RFC-0984 §Determinism
    /// Requirements; RFC-0985 §C7).
    #[must_use]
    pub fn with_retained_epochs(&self, retained_epochs: Arc<dyn RetainedEpochsSource>) -> Self {
        self.with_retention_boundary(Arc::new(
            self.boundary.with_retained_epochs(retained_epochs),
        ))
    }

    /// The retention boundary this registry writes through.
    #[must_use]
    pub fn retention_boundary(&self) -> &Arc<RetentionBoundary> {
        &self.boundary
    }

    /// Read the marks persisted beside the rows for `(chain_id,
    /// canonical_hash)` (RFC-0984 §R6).
    ///
    /// Returns them in ascending `(epoch, gap)` order for determinism.
    ///
    /// # Errors
    /// Never fails for the in-memory store; the `Result` matches the storage
    /// registry's read shape.
    pub fn retention_marks(
        &self,
        chain_id: &ChainId,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<RetentionMarkRecord>, DidRegistryError> {
        let mut records: Vec<RetentionMarkRecord> = self
            .marks
            .read()
            .iter()
            .filter(|entry| &entry.chain_id == chain_id && &entry.canonical_hash == canonical_hash)
            .map(|entry| entry.record.clone())
            .collect();
        records.sort_by_key(|record| (record.mark.epoch, record.mark.gap as u8));
        Ok(records)
    }
}

impl DidRegistry for InMemoryDidRegistry {
    fn register(
        &self,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        // The single-chain write resolves its retention policy through the
        // default (mainnet) namespace, matching `StoolapDidRegistry::register`.
        self.register_in_chain(&ChainId::default(), public_key, doc, authorization)
    }

    fn register_in_chain(
        &self,
        chain_id: &ChainId,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        // RFC-0983 §W4 requires every `DidRegistry` implementation, including
        // this one, to enforce the write authorization at the storage boundary.
        validate_document_write(public_key, &doc, authorization)?;
        let canonical_hash = crate::registry::canonical_hash_for_key(public_key);
        let mut guard = self.inner.write();
        let stored = guard.get(&canonical_hash).cloned();
        if let Some(existing) = &stored {
            if existing.revoked {
                return Err(DidRegistryError::AlreadyRevoked);
            }
        }
        enforce_epoch_rules(stored.as_ref(), &doc).map_err(|rule| {
            DidRegistryError::EpochViolation {
                public_key: *public_key,
                rule,
            }
        })?;
        // RFC-0984 §R4/§R5/§R6 — resolve the chain's regime/policy at the
        // current epoch and admit the write through the shared boundary.
        let mark = self
            .boundary
            .enforce_write(chain_id, &canonical_hash, stored.as_ref(), &doc)?;
        guard.insert(canonical_hash, doc);
        if let Some(record) = mark {
            self.marks.write().push(MarkEntry {
                chain_id: chain_id.clone(),
                canonical_hash,
                record,
            });
        }
        Ok(())
    }

    fn resolve(&self, canonical_hash: &[u8; 32]) -> Result<Option<DidDocument>, DidRegistryError> {
        let guard = self.inner.read();
        // Revoked → indistinguishable from unknown (fail-closed).
        Ok(guard.get(canonical_hash).cloned().filter(|d| !d.revoked))
    }

    fn revoke(&self, public_key: &[u8; 32]) -> Result<(), DidRegistryError> {
        // RFC-0975 Rule P3 and Rule G1, on the revoke path too: the row
        // is named by the **derived** identity, so the binding is
        // discharged where the record is stored and not only in the
        // handler above it. There is no spelling to supply, so there is
        // no spelling to get wrong.
        let canonical_hash = crate::registry::canonical_hash_for_key(public_key);
        let mut guard = self.inner.write();
        match guard.get_mut(&canonical_hash) {
            Some(existing) => {
                existing.revoked = true;
                Ok(())
            }
            None => Err(DidRegistryError::UnknownDid),
        }
    }

    fn list(&self) -> Result<Vec<DidDocument>, DidRegistryError> {
        let guard = self.inner.read();
        let mut docs: Vec<DidDocument> = guard.values().filter(|&d| !d.revoked).cloned().collect();
        // Sort by canonical_hash ascending for deterministic iteration.
        docs.sort_by_key(|d| {
            // DidDocument does not carry canonical_hash directly; consumers
            // who need hash→doc pairs should use `resolve` per-hash. Sort
            // here uses the public_key as a stable proxy (32 bytes; total
            // ordering) — deterministic across calls.
            d.public_key
        });
        Ok(docs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_signing::{install, proof_over, sample_public_key};
    use crate::DidCodec;
    use crate::{document_write_context, document_write_purpose, register_proof_purpose};

    /// A sample public key for `seed` — a real Ed25519 verifying key so a
    /// proof for it can be signed (RFC-0983 §W1).
    fn sample_key(seed: u8) -> [u8; 32] {
        sample_public_key(seed)
    }

    /// The canonical hash of `sample_key(seed)` — the pair a registry
    /// accepts (RFC-0873 Rule F7).
    fn sample_hash(seed: u8) -> [u8; 32] {
        crate::CanonicalCodec::mint(&sample_key(seed)).hash
    }

    fn sample_doc(seed: u8) -> DidDocument {
        DidDocument {
            public_key: sample_key(seed),
            revoked: false,
            ..Default::default()
        }
    }

    fn sample_auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
        install();
        register_proof_purpose(document_write_purpose());
        DocumentWriteAuthorization {
            proof: proof_over(
                seed,
                &document_write_purpose(),
                &document_write_context(doc),
            ),
        }
    }

    fn register_ok(r: &InMemoryDidRegistry, seed: u8, doc: DidDocument) {
        let auth = sample_auth(seed, &doc);
        r.register(&sample_key(seed), doc, Some(&auth))
            .expect("a root-key proof authorizes the write");
    }

    /// A registry whose default namespace carries a bound `ChainFixed`
    /// genesis for the tests that do not exercise a specific regime.
    fn configured_registry() -> InMemoryDidRegistry {
        InMemoryDidRegistry::default().with_chain_config(
            crate::test_helpers::chain_fixed_chain_config(crate::ChainId::default()),
        )
    }

    #[test]
    fn register_resolve_round_trip() {
        let r = configured_registry();
        let h = sample_hash(1);
        let d = sample_doc(1);
        register_ok(&r, 1, d.clone());
        let resolved = r.resolve(&h).unwrap();
        assert_eq!(resolved, Some(d));
    }

    #[test]
    fn register_upsert_overwrites_existing() {
        let r = configured_registry();
        let h = sample_hash(2);
        register_ok(&r, 2, sample_doc(2));
        let new_doc = DidDocument {
            public_key: sample_key(2),
            revoked: false,
            ..Default::default()
        };
        register_ok(&r, 2, new_doc.clone());
        assert_eq!(r.resolve(&h).unwrap(), Some(new_doc));
    }

    /// RFC-0873 Rule F7 / A5 — a hash that is not the mint of the stored key
    /// is rejected, so one key cannot be registered under two identities.
    #[test]
    fn register_rejects_hash_key_mismatch() {
        let r = configured_registry();
        let doc = DidDocument {
            public_key: [0xFFu8; 32],
            revoked: false,
            ..Default::default()
        };
        let auth = sample_auth(2, &sample_doc(2));
        let err = r.register(&sample_key(2), doc, Some(&auth)).unwrap_err();
        assert_eq!(err, DidRegistryError::HashMismatch);
        assert_eq!(r.resolve(&sample_hash(2)).unwrap(), None);
    }

    /// RFC-0983 §W1 — a direct `register` call with no proof is refused.
    #[test]
    fn register_refuses_without_proof() {
        let r = configured_registry();
        let err = r.register(&sample_key(1), sample_doc(1), None).unwrap_err();
        assert!(
            matches!(
                err,
                DidRegistryError::Authorization {
                    cause: crate::IdentityError::NoProofSupplied,
                    ..
                }
            ),
            "expected NoProofSupplied, got {err:?}"
        );
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), None);
    }

    /// RFC-0983 §W4 — the default `register_in_chain` forwards into the same
    /// enforcement body and refuses `None` identically.
    #[test]
    fn register_in_chain_refuses_without_proof() {
        let r = configured_registry();
        let chain = crate::ChainId::default();
        let err = r
            .register_in_chain(&chain, &sample_key(1), sample_doc(1), None)
            .unwrap_err();
        assert!(
            matches!(
                err,
                DidRegistryError::Authorization {
                    cause: crate::IdentityError::NoProofSupplied,
                    ..
                }
            ),
            "expected NoProofSupplied, got {err:?}"
        );
    }

    /// The same document through `register` and `register_in_chain` refuses
    /// identically (RFC-0983 §W4.1).
    #[test]
    fn both_write_methods_refuse_identically() {
        let r = configured_registry();
        let chain = crate::ChainId::default();
        let via_register = r.register(&sample_key(1), sample_doc(1), None).unwrap_err();
        let via_chain = r
            .register_in_chain(&chain, &sample_key(1), sample_doc(1), None)
            .unwrap_err();
        assert_eq!(via_register, via_chain);
    }

    /// RFC-0983 §W3 — a proof made under another purpose is refused.
    #[test]
    fn register_refuses_a_proof_under_another_purpose() {
        let r = configured_registry();
        let doc = sample_doc(1);
        let other_purpose = crate::ProofPurpose::derive("some-other-purpose/v1");
        install();
        register_proof_purpose(other_purpose);
        let wrong_proof = proof_over(1, &other_purpose, &document_write_context(&doc));
        let auth = DocumentWriteAuthorization { proof: wrong_proof };
        let err = r.register(&sample_key(1), doc, Some(&auth)).unwrap_err();
        assert!(
            matches!(
                err,
                DidRegistryError::Authorization {
                    cause: crate::IdentityError::ProofInvalid,
                    ..
                }
            ),
            "expected ProofInvalid, got {err:?}"
        );
    }

    #[test]
    fn resolve_unknown_returns_none() {
        let r = configured_registry();
        assert_eq!(r.resolve(&sample_hash(99)).unwrap(), None);
    }

    #[test]
    fn revoke_marks_resolve_none() {
        let r = configured_registry();
        let h = sample_hash(3);
        register_ok(&r, 3, sample_doc(3));
        r.revoke(&sample_key(3)).unwrap();
        // Revoked → indistinguishable from unknown.
        assert_eq!(r.resolve(&h).unwrap(), None);
    }

    #[test]
    fn revoke_unknown_errors() {
        let r = configured_registry();
        let err = r.revoke(&sample_key(42)).unwrap_err();
        assert_eq!(err, DidRegistryError::UnknownDid);
    }

    #[test]
    fn register_after_revoke_errors() {
        let r = configured_registry();
        register_ok(&r, 4, sample_doc(4));
        r.revoke(&sample_key(4)).unwrap();
        let err = r
            .register(
                &sample_key(4),
                sample_doc(4),
                Some(&sample_auth(4, &sample_doc(4))),
            )
            .unwrap_err();
        assert_eq!(err, DidRegistryError::AlreadyRevoked);
    }

    #[test]
    fn list_returns_all_active_dids() {
        let r = configured_registry();
        register_ok(&r, 10, sample_doc(10));
        register_ok(&r, 11, sample_doc(11));
        register_ok(&r, 12, sample_doc(12));
        r.revoke(&sample_key(11)).unwrap();
        let docs = r.list().unwrap();
        assert_eq!(docs.len(), 2);
        // Sorted by public_key (proxy for canonical_hash) ascending.
        assert_eq!(docs[0].public_key, sample_key(10));
        assert_eq!(docs[1].public_key, sample_key(12));
    }

    #[test]
    fn revoke_is_idempotent_for_already_revoked() {
        let r = configured_registry();
        register_ok(&r, 5, sample_doc(5));
        r.revoke(&sample_key(5)).unwrap();
        // Second revoke: row IS still present (just marked revoked), so
        // idempotent semantics — no error.
        r.revoke(&sample_key(5))
            .expect("idempotent revoke of revoked DID must succeed");
    }
    // -----------------------------------------------------------------------
    // RFC-0984 / RFC-0985 — retention policy boundary wiring (in-memory).
    // -----------------------------------------------------------------------

    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use octo_scope::{ScopeId, ScopeKind};

    use crate::chain::{
        amendment_context, chain_params_amendment_purpose, AmendmentAuthority, ChainConfigError,
        PayloadKind, ProposalPayload,
    };
    use crate::chain_config::{
        AmendmentAuthorization, ChainConfigStore, ParamsAmendment, ProposalRecord, ProposalSource,
    };
    use crate::retention::{
        BindingRegime, EnforcementClass, EpochRetentionError, EpochRetentionPolicy,
        EpochRetentionPolicyId, EpochRetentionPolicyRegistry, EpochRetentionPolicySnapshot,
        RetentionGap, RetentionHighWater, RetentionMark, RetentionMarkRecord, RetentionSelection,
        RetentionSelectionError, RetentionStrength,
    };
    use crate::rich_document::{CustodyPosture, VerificationMethod};
    use crate::signature_algorithm::{AlgorithmId, VerificationMethodId};
    use crate::GovernanceModelId;

    fn test_chain() -> crate::ChainId {
        crate::ChainId::default()
    }

    fn build_config(params: crate::ChainParams) -> Arc<ChainConfigStore> {
        let config = Arc::new(ChainConfigStore::new());
        let snapshot = EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new());
        config
            .bind_genesis(
                crate::test_helpers::test_chain_genesis(test_chain(), params),
                &snapshot,
            )
            .expect("test genesis binds");
        config
    }

    fn params_with(
        regime: BindingRegime,
        policy: EpochRetentionPolicyId,
        scope_map: BTreeMap<ScopeId, EpochRetentionPolicyId>,
    ) -> crate::ChainParams {
        crate::test_helpers::test_chain_params(regime, policy, scope_map)
    }

    fn registry_with_params(params: crate::ChainParams) -> InMemoryDidRegistry {
        InMemoryDidRegistry::default().with_chain_config(build_config(params))
    }

    fn selection_doc(seed: u8, selection: Option<RetentionSelection>) -> DidDocument {
        DidDocument {
            public_key: sample_key(seed),
            revoked: false,
            retention_selection: selection,
            ..Default::default()
        }
    }

    fn write_doc(
        r: &InMemoryDidRegistry,
        seed: u8,
        doc: DidDocument,
    ) -> Result<(), DidRegistryError> {
        let auth = sample_auth(seed, &doc);
        r.register(&sample_key(seed), doc, Some(&auth))
    }

    fn write_doc_in_chain(
        r: &InMemoryDidRegistry,
        chain: &crate::ChainId,
        seed: u8,
        doc: DidDocument,
    ) -> Result<(), DidRegistryError> {
        let auth = sample_auth(seed, &doc);
        r.register_in_chain(chain, &sample_key(seed), doc, Some(&auth))
    }

    fn epoch_clock(height: Arc<AtomicU64>) -> Arc<dyn octo_time::clock::EpochSource> {
        Arc::new(
            octo_time::epoch::ChainEpochSource::new(
                Arc::new(move || Some(height.load(Ordering::SeqCst))),
                1,
                3_600_000,
                0,
                1,
            )
            .expect("epoch source is admissible"),
        )
    }

    /// `ChainEpochSource` numbers the first epoch 1, so height `e - 1` reads
    /// epoch `e`.
    fn height_for_epoch(epoch: u64) -> u64 {
        epoch - 1
    }

    fn scope(seed: u8) -> ScopeId {
        ScopeId::new(ScopeKind::IDENTITY, [seed; 32])
    }

    fn test_method(id_seed: u8, epoch: u64) -> VerificationMethod {
        VerificationMethod::derived(
            VerificationMethodId::from_bytes([id_seed; 16]),
            AlgorithmId::derive("ed25519"),
            vec![id_seed; 32],
            crate::operational_key::OperationalPurpose::EnvelopeSign,
            epoch,
            CustodyPosture::Software,
        )
    }

    fn high_water(purpose: &str, epoch: u64) -> RetentionHighWater {
        RetentionHighWater {
            purpose: purpose.to_owned(),
            high_epoch: epoch,
        }
    }

    struct ExtensionPolicy {
        id: EpochRetentionPolicyId,
    }

    impl EpochRetentionPolicy for ExtensionPolicy {
        fn id(&self) -> EpochRetentionPolicyId {
            self.id
        }
        fn strength(&self) -> RetentionStrength {
            RetentionStrength::Unretained
        }
        fn admit(
            &self,
            _input: &crate::retention::EpochAdmissionInput<'_>,
        ) -> Result<crate::retention::EpochAdmission, EpochRetentionError> {
            Ok(crate::retention::EpochAdmission::Admitted)
        }
        fn enforcement(&self) -> EnforcementClass {
            EnforcementClass::ReportsOnly
        }
        fn does_not_protect_against(&self) -> &'static [RetentionGap] {
            &[]
        }
    }

    struct FixedRetainedEpochs(Vec<u64>);

    impl RetainedEpochsSource for FixedRetainedEpochs {
        fn retained_epochs(
            &self,
            _canonical_hash: &[u8; 32],
        ) -> Result<Vec<u64>, DidRegistryError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn unconfigured_chain_refuses_first_write_and_register_path() {
        let r = InMemoryDidRegistry::default();
        let doc = sample_doc(1);
        let err = write_doc(&r, 1, doc.clone()).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::ChainConfig(ChainConfigError::UnconfiguredChain {
                chain: test_chain()
            })
        );
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), None);

        // The explicit chain path refuses identically for an unconfigured
        // chain (no default regime anywhere).
        let chain = test_chain();
        let err = write_doc_in_chain(&r, &chain, 1, doc).unwrap_err();
        assert!(matches!(
            err,
            DidRegistryError::ChainConfig(ChainConfigError::UnconfiguredChain { .. })
        ));
    }

    #[test]
    fn chain_fixed_requires_none_selection_and_admits() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        let doc = sample_doc(1);
        write_doc(&r, 1, doc.clone()).expect("ChainFixed admits a None selection");
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), Some(doc));

        for selection in [
            RetentionSelection::Policy(EpochRetentionPolicyId::METHOD_SET_ONLY),
            RetentionSelection::Scope(scope(1)),
        ] {
            let err = write_doc(&r, 2, selection_doc(2, Some(selection))).unwrap_err();
            assert_eq!(
                err,
                DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
            );
        }
    }

    #[test]
    fn document_named_requires_policy_selection_and_refuses_unknown() {
        let r = registry_with_params(params_with(
            BindingRegime::DocumentNamed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        for selection in [None, Some(RetentionSelection::Scope(scope(1)))] {
            let err = write_doc(&r, 1, selection_doc(1, selection)).unwrap_err();
            assert_eq!(
                err,
                DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
            );
        }
        let unknown = EpochRetentionPolicyId(0x0010);
        let err = write_doc(
            &r,
            2,
            selection_doc(2, Some(RetentionSelection::Policy(unknown))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::UnknownPolicy {
                id: unknown
            })
        );
    }

    #[test]
    fn document_named_refuses_extension_policy_without_predecessor() {
        let extension_id = EpochRetentionPolicyId(0x0100);
        let policies = Arc::new(EpochRetentionPolicyRegistry::new());
        policies
            .register(Arc::new(ExtensionPolicy { id: extension_id }))
            .expect("extension policy registers");
        let r = InMemoryDidRegistry::default()
            .with_chain_config(build_config(params_with(
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::METHOD_SET_ONLY,
                BTreeMap::new(),
            )))
            .with_policies(policies);
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(extension_id))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(
                RetentionSelectionError::ExtensionPolicyNotSelectable {
                    policy: extension_id
                }
            )
        );
    }

    #[test]
    fn document_named_chain_floor_applies_on_first_write_and_update() {
        let r = registry_with_params(params_with(
            BindingRegime::DocumentNamed,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            BTreeMap::new(),
        ));
        let weak = EpochRetentionPolicyId::METHOD_SET_ONLY;
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(weak))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::BelowChainFloor {
                policy: weak,
                floor: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                policy_strength: RetentionStrength::Unretained,
                floor_strength: RetentionStrength::Marked,
            })
        );

        // A conforming first write lands; a later change to a below-floor
        // policy is still refused.
        write_doc(
            &r,
            1,
            selection_doc(
                1,
                Some(RetentionSelection::Policy(
                    EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                )),
            ),
        )
        .expect("at-floor first write");
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(weak))),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::BelowChainFloor { .. })
        ));
    }

    #[test]
    fn document_named_refuses_downgrade_and_permits_upgrade() {
        let r = registry_with_params(params_with(
            BindingRegime::DocumentNamed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        let strong = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let weaker = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
        write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(strong))),
        )
        .expect("first write at strong policy");
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(weaker))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::RetentionDowngrade {
                from: strong,
                to: weaker,
                from_strength: RetentionStrength::Ledgered,
                to_strength: RetentionStrength::Marked,
            })
        );

        // Upgrade is permitted.
        let r2 = registry_with_params(params_with(
            BindingRegime::DocumentNamed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        write_doc(
            &r2,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(weaker))),
        )
        .expect("first write at weaker policy");
        write_doc(
            &r2,
            1,
            selection_doc(1, Some(RetentionSelection::Policy(strong))),
        )
        .expect("upgrade from weaker to stronger is permitted");
    }

    #[test]
    fn document_named_extension_to_canonical_is_permitted() {
        let extension_id = EpochRetentionPolicyId(0x0100);
        let registry = EpochRetentionPolicyRegistry::new();
        let snapshot = EpochRetentionPolicySnapshot::of(&registry);
        let stored = selection_doc(1, Some(RetentionSelection::Policy(extension_id)));
        let incoming = selection_doc(
            1,
            Some(RetentionSelection::Policy(
                EpochRetentionPolicyId::METHOD_SET_ONLY,
            )),
        );
        let policy = snapshot
            .resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&stored),
                &incoming,
                Some(extension_id),
                EpochRetentionPolicyId::METHOD_SET_ONLY,
                Some(EpochRetentionPolicyId::METHOD_SET_ONLY),
            )
            .expect("moving from extension to canonical is always permitted");
        assert_eq!(policy.id(), EpochRetentionPolicyId::METHOD_SET_ONLY);
    }

    #[test]
    fn scope_mapped_requires_scope_shape_and_refuses_unmapped_scope() {
        let mut map = BTreeMap::new();
        map.insert(scope(1), EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        let r = registry_with_params(params_with(
            BindingRegime::ScopeMapped,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            map,
        ));
        for selection in [
            None,
            Some(RetentionSelection::Policy(
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            )),
        ] {
            let err = write_doc(&r, 1, selection_doc(1, selection)).unwrap_err();
            assert_eq!(
                err,
                DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
            );
        }
        let unmapped = scope(2);
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(unmapped))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::ScopeNotMapped {
                scope: unmapped
            })
        );
    }

    #[test]
    fn scope_mapped_refuses_downgrade_and_below_floor_over_resolved_ids() {
        // Downgrade: scope A → Ledgered, scope B → Marked. A move from A to
        // B is refused with the RESOLVED ids, not the scopes. The mapping is
        // published (the write, not the mapping, is refused).
        let mut map = BTreeMap::new();
        let scope_a = scope(1);
        let scope_b = scope(2);
        map.insert(scope_a, EpochRetentionPolicyId::APPEND_ONLY_LEDGER);
        map.insert(scope_b, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        let r = registry_with_params(params_with(
            BindingRegime::ScopeMapped,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            map,
        ));
        write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_a))),
        )
        .expect("first write under scope A");
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_b))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::RetentionDowngrade {
                from: EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
                to: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                from_strength: RetentionStrength::Ledgered,
                to_strength: RetentionStrength::Marked,
            })
        );

        // Below floor: chain floor Marked, incoming scope resolves Unretained.
        let mut map = BTreeMap::new();
        map.insert(scope_a, EpochRetentionPolicyId::METHOD_SET_ONLY);
        let r = registry_with_params(params_with(
            BindingRegime::ScopeMapped,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            map,
        ));
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_a))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::BelowChainFloor {
                policy: EpochRetentionPolicyId::METHOD_SET_ONLY,
                floor: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                policy_strength: RetentionStrength::Unretained,
                floor_strength: RetentionStrength::Marked,
            })
        );
    }

    struct RecordSource {
        record: ProposalRecord,
    }

    impl ProposalSource for RecordSource {
        fn lookup(&self, proposal_id: &[u8; 32]) -> Option<ProposalRecord> {
            (self.record.proposal_id == *proposal_id).then(|| self.record.clone())
        }
    }

    #[test]
    fn scope_mapped_pending_amendment_does_not_affect_before_boundary_and_does_after() {
        install();
        let chain = test_chain();
        let authority_seed = 7u8;
        let authority_pk = sample_public_key(authority_seed);
        let authority_did = crate::did_forms::canonical_did_from_key(&authority_pk)
            .as_str()
            .to_owned();

        let scope_a = scope(1);
        let scope_b = scope(2);
        let mut genesis_map = BTreeMap::new();
        genesis_map.insert(scope_a, EpochRetentionPolicyId::APPEND_ONLY_LEDGER);
        genesis_map.insert(scope_b, EpochRetentionPolicyId::APPEND_ONLY_LEDGER);
        let genesis_params = params_with(
            BindingRegime::ScopeMapped,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            genesis_map,
        );
        let genesis = crate::ChainGenesis {
            chain_id: chain.clone(),
            genesis_epoch: 1,
            params: genesis_params.clone(),
            amendment_authority: AmendmentAuthority {
                authority_did: authority_did.clone(),
                governance_model: GovernanceModelId::DAO,
            },
        };
        let snapshot = EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new());
        let config = Arc::new(ChainConfigStore::new());
        config
            .bind_genesis(genesis, &snapshot)
            .expect("genesis binds");

        let height = Arc::new(AtomicU64::new(height_for_epoch(1)));
        let r = InMemoryDidRegistry::default()
            .with_chain_config(config.clone())
            .with_epoch_source(epoch_clock(height.clone()));

        let mut replacement = genesis_params;
        replacement
            .retention_scope_policy
            .insert(scope_b, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        let proposal_id = [0x21u8; 32];
        let payload = ProposalPayload {
            kind: PayloadKind::CHAIN_PARAMS,
            body: vec![0x01],
        };
        let proof = proof_over(
            authority_seed,
            &chain_params_amendment_purpose(),
            &amendment_context(&chain, &proposal_id, &replacement),
        );
        let authorization = AmendmentAuthorization {
            authority_did: authority_did.clone(),
            authority_doc: DidDocument {
                public_key: authority_pk,
                ..Default::default()
            },
            proof,
        };
        let source = RecordSource {
            record: ProposalRecord {
                chain_id: chain.clone(),
                proposal_id,
                derived_proposal_id: proposal_id,
                payload: payload.clone(),
                approved: true,
            },
        };
        let request = ParamsAmendment {
            chain: &chain,
            proposal_id: &proposal_id,
            payload: &payload,
            params: replacement,
            proposed_at_epoch: 1,
            applies_at_epoch: 2,
            authorization: &authorization,
            retention: &snapshot,
        };
        config
            .amend_params(&source, &request)
            .expect("pending amendment accepted");

        // Epoch 1: the pending amendment is not active. A move from scope A
        // to scope B still resolves both to APPEND_ONLY_LEDGER, and lands.
        write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_a))),
        )
        .expect("first write under scope A at epoch 1");
        write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_b))),
        )
        .expect("pending amendment must not affect epoch 1");
        // Restore stored selection to scope A before the boundary.
        write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_a))),
        )
        .expect("restore scope A");

        // Epoch 2: the boundary applies the amendment, scope B now resolves to
        // DOCUMENT_HIGH_WATER, and the same move is a downgrade.
        height.store(height_for_epoch(2), Ordering::SeqCst);
        let err = write_doc(
            &r,
            1,
            selection_doc(1, Some(RetentionSelection::Scope(scope_b))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::RetentionDowngrade {
                from: EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
                to: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                from_strength: RetentionStrength::Ledgered,
                to_strength: RetentionStrength::Marked,
            })
        );
    }

    #[test]
    fn document_high_water_persists_and_refuses_lowering() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            BTreeMap::new(),
        ));
        let mut doc = sample_doc(1);
        doc.retention_high_water = vec![high_water("envelope-sign", 5)];
        write_doc(&r, 1, doc.clone()).expect("first high-water write");
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), Some(doc));

        let mut lower = sample_doc(1);
        lower.retention_high_water = vec![high_water("envelope-sign", 4)];
        let err = write_doc(&r, 1, lower).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::EpochEvicted { epoch: 5 })
        );
    }

    #[test]
    fn malformed_high_water_is_refused_indeterminate() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            BTreeMap::new(),
        ));
        let mut doc = sample_doc(1);
        doc.retention_high_water = vec![high_water("z-purpose", 1), high_water("a-purpose", 2)];
        let err = write_doc(&r, 1, doc).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::Indeterminate {
                reason: "high-water malformed"
            })
        );
    }

    #[test]
    fn method_set_only_still_refuses_incoming_epoch_reuse() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        // E1: duplicate (purpose, epoch) in the incoming document.
        let mut duplicate = sample_doc(1);
        duplicate.verification_methods = vec![test_method(2, 4), test_method(3, 4)];
        let err = write_doc(&r, 1, duplicate).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::EpochViolation {
                public_key: sample_key(1),
                rule: crate::EpochRule::DuplicateEpoch,
            }
        );

        // E3: resurrection of a stored revoked epoch.
        let mut revoked = test_method(2, 2);
        revoked.revoked_at = Some(3);
        let mut stored_doc = sample_doc(1);
        stored_doc.verification_methods = vec![revoked];
        write_doc(&r, 1, stored_doc).expect("seed revoked method");

        let mut resurrect = sample_doc(1);
        resurrect.verification_methods = vec![test_method(3, 2)];
        let err = write_doc(&r, 1, resurrect).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::EpochViolation {
                public_key: sample_key(1),
                rule: crate::EpochRule::Resurrection,
            }
        );
    }

    #[test]
    fn append_only_ledger_uses_supplied_retained_epochs() {
        let params = params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
            BTreeMap::new(),
        );
        let r = InMemoryDidRegistry::default()
            .with_chain_config(build_config(params.clone()))
            .with_retained_epochs(Arc::new(FixedRetainedEpochs(vec![7])));

        // A retained epoch reused in an incoming derived method is refused.
        let mut reuse = sample_doc(1);
        reuse.verification_methods = vec![test_method(2, 7)];
        let err = write_doc(&r, 1, reuse).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::EpochReused { epoch: 7 })
        );

        // A fresh epoch is admitted.
        let mut fresh = sample_doc(1);
        fresh.verification_methods = vec![test_method(2, 8)];
        write_doc(&r, 1, fresh.clone()).expect("fresh epoch admitted");
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), Some(fresh));
    }

    #[test]
    fn append_only_ledger_refuses_evicting_an_unretained_epoch() {
        let params = params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
            BTreeMap::new(),
        );
        let r = InMemoryDidRegistry::default()
            .with_chain_config(build_config(params))
            .with_retained_epochs(Arc::new(FixedRetainedEpochs(vec![])));
        let mut stored = sample_doc(1);
        stored.verification_methods = vec![test_method(2, 5)];
        write_doc(&r, 1, stored).expect("first write");
        let err = write_doc(&r, 1, sample_doc(1)).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::EpochEvicted { epoch: 5 })
        );
    }

    #[test]
    fn mark_and_report_stores_mark_beside_row_without_altering_document() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::MARK_AND_REPORT,
            BTreeMap::new(),
        ));
        let mut stored = sample_doc(1);
        stored.retention_high_water = vec![high_water("envelope-sign", 5)];
        write_doc(&r, 1, stored).expect("first write under mark-and-report");
        assert!(r
            .retention_marks(&test_chain(), &sample_hash(1))
            .unwrap()
            .is_empty());

        // Dropping the high-water entry is an EpochEvicted the wrapper reports
        // as a mark rather than refusing.
        let incoming = sample_doc(1);
        write_doc(&r, 1, incoming.clone()).expect("write lands with a mark");
        // The stored document body is exactly the incoming document: no mark
        // was injected into it.
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), Some(incoming));
        let marks = r.retention_marks(&test_chain(), &sample_hash(1)).unwrap();
        assert_eq!(
            marks,
            vec![RetentionMarkRecord {
                identity: crate::did_forms::canonical_did_from_key(&sample_key(1))
                    .as_str()
                    .to_owned(),
                mark: RetentionMark {
                    epoch: 5,
                    gap: RetentionGap::RecordLoss,
                },
            }]
        );
    }

    #[test]
    fn non_high_water_policy_refuses_document_carried_high_water() {
        let r = registry_with_params(params_with(
            BindingRegime::ChainFixed,
            EpochRetentionPolicyId::METHOD_SET_ONLY,
            BTreeMap::new(),
        ));
        let mut doc = sample_doc(1);
        doc.retention_high_water = vec![high_water("envelope-sign", 5)];
        let err = write_doc(&r, 1, doc).unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::Indeterminate {
                reason: "high-water malformed",
            })
        );
        assert_eq!(r.resolve(&sample_hash(1)).unwrap(), None);

        // An empty vector under the same policy is admitted.
        write_doc(&r, 1, sample_doc(1)).expect("empty high-water admitted");
    }
}
