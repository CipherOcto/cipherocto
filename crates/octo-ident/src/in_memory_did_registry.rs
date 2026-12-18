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
    canonical_hash_for_key, enforce_epoch_rules, validate_document_write, DidDocument, DidRegistry,
    DidRegistryError, DocumentWriteAuthorization, LedgerRetainedEpochs, RetainedEpochsSource,
    RetentionAnchorSurface, RetentionBoundary,
};
use crate::retention::{EpochRetentionPolicyRegistry, RetentionMarkRecord};
use crate::retention_record::{
    verify_append_record, EpochRetentionRecord, PublishedRetentionAnchor, RetentionAnchor,
    RetentionAnchorStore, RetentionLedger, RetentionRecordError, SignedEpochRecord,
};
use crate::signature_algorithm::SignatureAlgorithm;

/// One persisted mark, keyed by the write's chain and canonical hash.
#[derive(Clone)]
struct MarkEntry {
    chain_id: ChainId,
    canonical_hash: [u8; 32],
    record: RetentionMarkRecord,
}

/// One in-memory ledger row: the signed record and whether a policy has
/// pruned it from the presented ledger.
#[derive(Clone)]
struct LedgerRow {
    record: EpochRetentionRecord,
    signature: Vec<u8>,
    pruned: bool,
}

/// The in-memory counterpart of the persistent retention ledger and anchor
/// store (RFC-0985 §C7; missions 0985-retention-ledger-storage and
/// 0985-the-retention-anchor).
///
/// Records are held per canonical hash in ascending epoch order. Pruning marks
/// a row pruned in the presented ledger while keeping it in the full written
/// prefix, so an anchor over the prefix never changes.
#[derive(Default)]
pub struct InMemoryRetentionLedger {
    entries: RwLock<HashMap<[u8; 32], Vec<LedgerRow>>>,
    anchors: RwLock<HashMap<[u8; 32], Vec<PublishedRetentionAnchor>>>,
}

impl std::fmt::Debug for InMemoryRetentionLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InMemoryRetentionLedger")
            .field("identities", &self.entries.read().len())
            .field("anchored_identities", &self.anchors.read().len())
            .finish()
    }
}

impl InMemoryRetentionLedger {
    /// An empty in-memory ledger and anchor store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn signed(rows: &[LedgerRow]) -> Vec<SignedEpochRecord> {
        let mut out: Vec<SignedEpochRecord> = rows
            .iter()
            .map(|row| SignedEpochRecord {
                record: row.record.clone(),
                signature: row.signature.clone(),
            })
            .collect();
        out.sort_by_key(|signed| signed.record.epoch);
        out
    }
}

impl RetentionLedger for InMemoryRetentionLedger {
    fn append_signed_record(
        &self,
        canonical_hash: &[u8; 32],
        signed: &SignedEpochRecord,
        root_public_key: &[u8; 32],
        algorithm: &dyn SignatureAlgorithm,
    ) -> Result<(), DidRegistryError> {
        if canonical_hash_for_key(root_public_key) != *canonical_hash
            && root_public_key != canonical_hash
        {
            return Err(DidRegistryError::HashMismatch);
        }
        let mut guard = self.entries.write();
        let rows = guard.entry(*canonical_hash).or_default();
        let existing: Vec<EpochRetentionRecord> =
            rows.iter().map(|row| row.record.clone()).collect();
        let identity = signed.record.identity.clone();
        verify_append_record(&existing, signed, &identity, root_public_key, algorithm)
            .map_err(DidRegistryError::RetentionLedger)?;
        rows.push(LedgerRow {
            record: signed.record.clone(),
            signature: signed.signature.clone(),
            pruned: false,
        });
        rows.sort_by_key(|row| row.record.epoch);
        Ok(())
    }

    fn signed_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError> {
        let guard = self.entries.read();
        let presented: Vec<LedgerRow> = guard
            .get(canonical_hash)
            .map(|rows| rows.iter().filter(|row| !row.pruned).cloned().collect())
            .unwrap_or_default();
        Ok(Self::signed(&presented))
    }

    fn full_prefix_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError> {
        let guard = self.entries.read();
        Ok(guard
            .get(canonical_hash)
            .map(|rows| Self::signed(rows))
            .unwrap_or_default())
    }

    fn prune_before(&self, canonical_hash: &[u8; 32], cutoff: u64) -> Result<(), DidRegistryError> {
        let mut guard = self.entries.write();
        if let Some(rows) = guard.get_mut(canonical_hash) {
            for row in rows.iter_mut() {
                if row.record.epoch < cutoff {
                    row.pruned = true;
                }
            }
        }
        Ok(())
    }
}

impl RetentionAnchorStore for InMemoryRetentionLedger {
    fn publish_anchor(
        &self,
        canonical_hash: &[u8; 32],
        anchor: &RetentionAnchor,
        published_at_epoch: u64,
    ) -> Result<(), DidRegistryError> {
        let mut guard = self.anchors.write();
        let anchors = guard.entry(*canonical_hash).or_default();
        if anchors
            .iter()
            .any(|published| published.published_at_epoch == published_at_epoch)
        {
            return Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorAlreadyPublishedAtEpoch {
                    epoch: published_at_epoch,
                },
            ));
        }
        anchors.push(PublishedRetentionAnchor {
            anchor: anchor.clone(),
            published_at_epoch,
        });
        Ok(())
    }

    fn latest_anchor(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<PublishedRetentionAnchor>, DidRegistryError> {
        let guard = self.anchors.read();
        Ok(guard.get(canonical_hash).and_then(|anchors| {
            anchors
                .iter()
                .max_by_key(|published| published.published_at_epoch)
                .cloned()
        }))
    }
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
/// [`Self::with_epoch_source`], [`Self::with_retained_epochs`],
/// [`Self::with_ledger`]).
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
    /// The in-memory retention ledger and anchor store (RFC-0985 §C7).
    ledger: Arc<InMemoryRetentionLedger>,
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
            ledger: Arc::new(InMemoryRetentionLedger::new()),
        }
    }

    /// Replace the retention boundary wiring.
    #[must_use]
    pub fn with_retention_boundary(&self, boundary: Arc<RetentionBoundary>) -> Self {
        Self {
            inner: RwLock::new(self.inner.read().clone()),
            marks: RwLock::new(self.marks.read().clone()),
            boundary,
            ledger: Arc::clone(&self.ledger),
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

    /// The in-memory retention ledger this registry persists records in and
    /// reads anchors from (RFC-0985 §C7; mission 0985-retention-ledger-storage).
    #[must_use]
    pub fn retention_ledger(&self) -> Arc<InMemoryRetentionLedger> {
        Arc::clone(&self.ledger)
    }

    /// Install the ledger-backed retained-epochs provider over this registry's
    /// in-memory retention ledger (RFC-0984 §R2; RFC-0985 §C7; mission
    /// 0985-retention-ledger-storage).
    ///
    /// A default construction keeps [`crate::NoRetainedEpochs`] and returns no
    /// retained epochs; nothing is fabricated.
    #[must_use]
    pub fn with_ledger(&self) -> Self {
        let provider: Arc<dyn RetainedEpochsSource> = Arc::new(LedgerRetainedEpochs::new(
            Arc::clone(&self.ledger) as Arc<dyn RetentionLedger>,
        ));
        self.with_retained_epochs(provider)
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

impl RetentionLedger for InMemoryDidRegistry {
    fn append_signed_record(
        &self,
        canonical_hash: &[u8; 32],
        signed: &SignedEpochRecord,
        root_public_key: &[u8; 32],
        algorithm: &dyn SignatureAlgorithm,
    ) -> Result<(), DidRegistryError> {
        self.ledger
            .append_signed_record(canonical_hash, signed, root_public_key, algorithm)
    }

    fn signed_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError> {
        self.ledger.signed_records(canonical_hash)
    }

    fn full_prefix_records(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Vec<SignedEpochRecord>, DidRegistryError> {
        self.ledger.full_prefix_records(canonical_hash)
    }

    fn prune_before(&self, canonical_hash: &[u8; 32], cutoff: u64) -> Result<(), DidRegistryError> {
        self.ledger.prune_before(canonical_hash, cutoff)
    }
}

impl RetentionAnchorStore for InMemoryDidRegistry {
    fn publish_anchor(
        &self,
        canonical_hash: &[u8; 32],
        anchor: &RetentionAnchor,
        published_at_epoch: u64,
    ) -> Result<(), DidRegistryError> {
        self.ledger
            .publish_anchor(canonical_hash, anchor, published_at_epoch)
    }

    fn latest_anchor(
        &self,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<PublishedRetentionAnchor>, DidRegistryError> {
        self.ledger.latest_anchor(canonical_hash)
    }
}

impl RetentionAnchorSurface for InMemoryDidRegistry {
    fn retention_boundary(&self) -> &Arc<RetentionBoundary> {
        InMemoryDidRegistry::retention_boundary(self)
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
    fn no_epoch_source_resolves_boundary_at_genesis_epoch() {
        // RFC-0985 §C3.1.2: with no EpochSource injected the boundary resolves
        // at the bound ChainGenesis::genesis_epoch, not at zero or a clock.
        let chain = test_chain();
        let snapshot = EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new());
        let mut genesis = crate::test_helpers::test_chain_genesis(
            chain.clone(),
            params_with(
                BindingRegime::ChainFixed,
                EpochRetentionPolicyId::METHOD_SET_ONLY,
                BTreeMap::new(),
            ),
        );
        genesis.genesis_epoch = 5;
        let config = Arc::new(ChainConfigStore::new());
        config
            .bind_genesis(genesis, &snapshot)
            .expect("genesis binds");
        let r = InMemoryDidRegistry::default().with_chain_config(config.clone());

        write_doc(&r, 1, sample_doc(1)).expect("first write at the genesis epoch");

        assert_eq!(config.highest_resolved_epoch(&chain), Some(5));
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

    #[test]
    fn scope_mapped_mapping_is_per_chain_and_other_chain_mapping_is_not_read() {
        let mainnet = crate::ChainId::new(crate::CIPHEROCTO_MAINNET).unwrap();
        let testnet = crate::ChainId::new(crate::CIPHEROCTO_TESTNET).unwrap();
        let shared_scope = scope(1);
        let mainnet_only = scope(2);
        let testnet_only = scope(3);

        let mut mainnet_map = BTreeMap::new();
        mainnet_map.insert(shared_scope, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        mainnet_map.insert(mainnet_only, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        let mut testnet_map = BTreeMap::new();
        testnet_map.insert(shared_scope, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
        testnet_map.insert(testnet_only, EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);

        let config = Arc::new(ChainConfigStore::new());
        let snapshot = EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new());
        config
            .bind_genesis(
                crate::test_helpers::test_chain_genesis(
                    mainnet.clone(),
                    params_with(
                        BindingRegime::ScopeMapped,
                        EpochRetentionPolicyId::METHOD_SET_ONLY,
                        mainnet_map,
                    ),
                ),
                &snapshot,
            )
            .expect("mainnet genesis binds");
        config
            .bind_genesis(
                crate::test_helpers::test_chain_genesis(
                    testnet.clone(),
                    params_with(
                        BindingRegime::ScopeMapped,
                        EpochRetentionPolicyId::METHOD_SET_ONLY,
                        testnet_map,
                    ),
                ),
                &snapshot,
            )
            .expect("testnet genesis binds");

        let r = InMemoryDidRegistry::default().with_chain_config(config);

        // A scope mapped on testnet only is refused on mainnet even though the
        // sibling chain is configured and maps it.
        let err = write_doc_in_chain(
            &r,
            &mainnet,
            11,
            selection_doc(11, Some(RetentionSelection::Scope(testnet_only))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::ScopeNotMapped {
                scope: testnet_only
            })
        );

        // And symmetrically for a scope mapped on mainnet only.
        let err = write_doc_in_chain(
            &r,
            &testnet,
            12,
            selection_doc(12, Some(RetentionSelection::Scope(mainnet_only))),
        )
        .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::ScopeNotMapped {
                scope: mainnet_only
            })
        );

        // A scope mapped on both chains is admitted on both independently.
        write_doc_in_chain(
            &r,
            &mainnet,
            13,
            selection_doc(13, Some(RetentionSelection::Scope(shared_scope))),
        )
        .expect("shared scope on mainnet");
        write_doc_in_chain(
            &r,
            &testnet,
            14,
            selection_doc(14, Some(RetentionSelection::Scope(shared_scope))),
        )
        .expect("shared scope on testnet");
    }
}

#[cfg(test)]
mod retention_ledger_tests {
    //! Persistent retention ledger and anchor substrate over the in-memory
    //! registry (RFC-0985 §C7; missions 0985-retention-ledger-storage and
    //! 0985-the-retention-anchor).

    use std::collections::BTreeMap;

    use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

    use super::*;
    use crate::registry::{
        canonical_hash_for_key, resolve_anchor_witness, DidRegistry, DocumentWriteAuthorization,
    };
    use crate::retention::{BindingRegime, EpochRetentionError, EpochRetentionPolicyId};
    use crate::retention_record::{
        append_epoch_record, build_proof, epoch_record_signature_preimage, genesis_previous,
        record_link, retention_merkle_root, verify_consistency_proof, verify_retention_anchor,
        AnchorWitness, EpochRetentionRecord, PublishedRetentionAnchor, RetentionLedger,
        RetentionRecordError, SignedEpochRecord,
    };
    use crate::signature_algorithm::{AlgorithmId, SignatureAlgorithm, SignatureError, ZkSupport};

    const TEST_ALG: &str = "ledger-test-ed25519";

    struct TestEd25519;

    impl SignatureAlgorithm for TestEd25519 {
        fn id(&self) -> AlgorithmId {
            AlgorithmId::derive(TEST_ALG)
        }

        fn name(&self) -> &'static str {
            TEST_ALG
        }

        fn public_key_len(&self) -> usize {
            32
        }

        fn signature_len(&self) -> usize {
            64
        }

        fn zk_support(&self) -> ZkSupport {
            ZkSupport::None
        }

        fn verify(
            &self,
            public_key: &[u8],
            message: &[u8],
            signature: &[u8],
        ) -> Result<(), SignatureError> {
            if public_key.len() != 32 {
                return Err(SignatureError::BadKeyLength {
                    alg: TEST_ALG,
                    got: public_key.len(),
                    expected: 32,
                });
            }
            if signature.len() != 64 {
                return Err(SignatureError::BadSignatureLength {
                    alg: TEST_ALG,
                    got: signature.len(),
                    expected: 64,
                });
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(public_key);
            let verifying =
                VerifyingKey::from_bytes(&key).map_err(|_| SignatureError::Invalid(TEST_ALG))?;
            let mut sig = [0u8; 64];
            sig.copy_from_slice(signature);
            verifying
                .verify_strict(message, &Signature::from_bytes(&sig))
                .map_err(|_| SignatureError::Invalid(TEST_ALG))
        }
    }

    fn key(seed: u8) -> SigningKey {
        crate::test_signing::sample_signing_key(seed)
    }

    fn pubkey(key: &SigningKey) -> [u8; 32] {
        key.verifying_key().to_bytes()
    }

    fn did_of(public_key: &[u8; 32]) -> String {
        crate::did_forms::canonical_did_from_key(public_key)
            .as_str()
            .to_owned()
    }

    fn sign_bytes(key: &SigningKey, preimage: &[u8]) -> Vec<u8> {
        key.sign(preimage).to_bytes().to_vec()
    }

    fn signed_at(
        ledger: &[EpochRetentionRecord],
        identity: &str,
        epoch: u64,
        key: &SigningKey,
        body: &[u8],
    ) -> SignedEpochRecord {
        let record = append_epoch_record(ledger, identity, epoch, body.to_vec()).expect("author");
        let signature = sign_bytes(key, &epoch_record_signature_preimage(&record));
        SignedEpochRecord { record, signature }
    }

    fn write_auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
        crate::test_signing::install();
        crate::register_proof_purpose(crate::document_write_purpose());
        DocumentWriteAuthorization {
            proof: crate::test_signing::proof_over(
                seed,
                &crate::document_write_purpose(),
                &crate::document_write_context(doc),
            ),
        }
    }

    fn chain_with_authority(
        chain: ChainId,
        authority_did: String,
        policy: EpochRetentionPolicyId,
    ) -> Arc<ChainConfigStore> {
        let params = crate::test_helpers::test_chain_params(
            BindingRegime::ChainFixed,
            policy,
            BTreeMap::new(),
        );
        let mut genesis = crate::test_helpers::test_chain_genesis(chain, params);
        genesis.amendment_authority.authority_did = authority_did;
        crate::test_helpers::configured_chain_config(genesis)
    }

    fn configured_registry_with_holder(
        witness_seed: u8,
        holder_seed: u8,
        policy: EpochRetentionPolicyId,
    ) -> (InMemoryDidRegistry, ChainId, Arc<ChainConfigStore>) {
        let chain = ChainId::default();
        let witness_did = did_of(&pubkey(&key(witness_seed)));
        let config = chain_with_authority(chain.clone(), witness_did, policy);
        let reg = InMemoryDidRegistry::new()
            .with_chain_config(Arc::clone(&config))
            .with_ledger();
        for seed in [witness_seed, holder_seed] {
            let doc = DidDocument {
                public_key: pubkey(&key(seed)),
                revoked: false,
                ..Default::default()
            };
            reg.register_in_chain(
                &chain,
                &pubkey(&key(seed)),
                doc.clone(),
                Some(&write_auth(seed, &doc)),
            )
            .expect("register fixture identity");
        }
        (reg, chain, config)
    }

    struct TestWitness {
        did: String,
        key: SigningKey,
    }

    impl AnchorWitness for TestWitness {
        fn witness_did(&self) -> &str {
            &self.did
        }

        fn sign_anchor(&self, preimage: &[u8]) -> Vec<u8> {
            sign_bytes(&self.key, preimage)
        }
    }

    #[test]
    fn ledger_round_trip_links_non_contiguous_epochs_and_proves_inclusion() {
        let root = key(1);
        let root_pk = pubkey(&root);
        let hash = canonical_hash_for_key(&root_pk);
        let identity = did_of(&root_pk);
        let reg = InMemoryDidRegistry::new();

        let mut records: Vec<EpochRetentionRecord> = Vec::new();
        let mut expected: Vec<SignedEpochRecord> = Vec::new();
        for epoch in [2u64, 9, 20] {
            let signed = signed_at(
                &records,
                &identity,
                epoch,
                &root,
                format!("fact-{epoch}").as_bytes(),
            );
            reg.append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
                .expect("append");
            records.push(signed.record.clone());
            expected.push(signed);
        }

        // Non-contiguous epochs link to the greatest lower epoch, not epoch - 1.
        assert_eq!(records[0].previous, genesis_previous(&identity));
        assert_eq!(records[1].previous, record_link(&records[0]));
        assert_eq!(records[2].previous, record_link(&records[1]));
        assert_ne!(records[1].previous, genesis_previous(&identity));

        assert_eq!(reg.signed_records(&hash).unwrap(), expected);
        assert_eq!(reg.full_prefix_records(&hash).unwrap(), expected);

        // Inclusion proofs over the stored records verify.
        let root_hash = retention_merkle_root(&records, &identity).unwrap();
        for record in &records {
            let proof = build_proof(&records, &identity, record.epoch).unwrap();
            assert_eq!(proof.root, root_hash);
            verify_consistency_proof(record, &proof).unwrap();
        }
    }

    #[test]
    fn append_refuses_bad_signature_reserved_epoch_order_link_rewrite_and_hash() {
        let root = key(1);
        let root_pk = pubkey(&root);
        let hash = canonical_hash_for_key(&root_pk);
        let identity = did_of(&root_pk);
        let reg = InMemoryDidRegistry::new();

        let first = signed_at(&[], &identity, 5, &root, b"fact-5");
        reg.append_signed_record(&hash, &first, &root_pk, &TestEd25519)
            .expect("seed record");
        let ledger = vec![first.record.clone()];

        // A forged signature is refused before linkage.
        let forged = {
            let record = append_epoch_record(&ledger, &identity, 9, b"forged".to_vec()).unwrap();
            let signature = sign_bytes(&key(2), &epoch_record_signature_preimage(&record));
            SignedEpochRecord { record, signature }
        };
        assert_eq!(
            reg.append_signed_record(&hash, &forged, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::SignatureInvalid { epoch: 9 }
            ))
        );

        // A tampered payload no longer matches its signature.
        let tampered = {
            let mut signed = signed_at(&ledger, &identity, 9, &root, b"payload");
            signed.record.body = b"rewritten".to_vec();
            signed
        };
        assert_eq!(
            reg.append_signed_record(&hash, &tampered, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::SignatureInvalid { epoch: 9 }
            ))
        );

        // RESERVED_EPOCH (zero) is refused.
        let reserved = {
            let record = EpochRetentionRecord {
                identity: identity.clone(),
                epoch: 0,
                previous: genesis_previous(&identity),
                body: b"reserved".to_vec(),
            };
            let signature = sign_bytes(&root, &epoch_record_signature_preimage(&record));
            SignedEpochRecord { record, signature }
        };
        assert_eq!(
            reg.append_signed_record(&hash, &reserved, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::ReservedEpoch { epoch: 0 }
            ))
        );

        // A non-ascending epoch is refused.
        let lower = signed_at(&[], &identity, 3, &root, b"lower");
        assert_eq!(
            reg.append_signed_record(&hash, &lower, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::EpochNotAscending {
                    previous: 5,
                    current: 3,
                }
            ))
        );

        // A rewrite of an earlier epoch is refused as a duplicate.
        let rewrite = signed_at(&[], &identity, 5, &root, b"rewritten-5");
        assert_eq!(
            reg.append_signed_record(&hash, &rewrite, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::DuplicateEpoch { epoch: 5 }
            ))
        );

        // A validly signed record with a broken previous link is refused.
        let broken = {
            let record = EpochRetentionRecord {
                identity: identity.clone(),
                epoch: 9,
                previous: [0xFF; 32],
                body: b"broken-link".to_vec(),
            };
            let signature = sign_bytes(&root, &epoch_record_signature_preimage(&record));
            SignedEpochRecord { record, signature }
        };
        assert_eq!(
            reg.append_signed_record(&hash, &broken, &root_pk, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::PreviousMismatch {
                    epoch: 9,
                    expected: record_link(&first.record),
                    found: [0xFF; 32],
                }
            ))
        );

        // A root key that does not name the canonical hash is refused.
        let other_pk = pubkey(&key(3));
        let valid = signed_at(&ledger, &identity, 9, &root, b"valid");
        assert_eq!(
            reg.append_signed_record(&hash, &valid, &other_pk, &TestEd25519),
            Err(DidRegistryError::HashMismatch)
        );

        // Nothing refused was persisted.
        assert_eq!(reg.signed_records(&hash).unwrap(), vec![first]);
    }

    #[test]
    fn ledger_backed_source_feeds_append_only_ledger_admission() {
        let chain = ChainId::default();
        let config = chain_with_authority(
            chain.clone(),
            did_of(&pubkey(&key(7))),
            EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
        );
        let reg = InMemoryDidRegistry::new()
            .with_chain_config(Arc::clone(&config))
            .with_ledger();

        let root = key(1);
        let root_pk = pubkey(&root);
        let hash = canonical_hash_for_key(&root_pk);
        let identity = did_of(&root_pk);
        let signed = signed_at(&[], &identity, 9, &root, b"retained-9");
        reg.append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
            .expect("append");

        // The boundary's retained-epochs provider reads the stored ledger.
        let doc = DidDocument {
            public_key: root_pk,
            revoked: false,
            ..Default::default()
        };
        reg.register_in_chain(&chain, &root_pk, doc.clone(), Some(&write_auth(1, &doc)))
            .expect("holder document registers");

        let incoming_reuse = DidDocument {
            public_key: root_pk,
            revoked: false,
            verification_methods: vec![crate::VerificationMethod::derived(
                crate::VerificationMethodId::from_bytes([2; 16]),
                AlgorithmId::derive("ed25519"),
                vec![2; 32],
                crate::operational_key::OperationalPurpose::EnvelopeSign,
                9,
                crate::CustodyPosture::Software,
            )],
            ..Default::default()
        };
        let err = reg
            .retention_boundary()
            .enforce_write(&chain, &hash, Some(&doc), &incoming_reuse)
            .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::EpochReused { epoch: 9 })
        );

        // An eviction of a derived method whose epoch the ledger does not hold
        // is refused; an epoch the ledger does hold is allowed to be evicted.
        let stored_with_4 = DidDocument {
            public_key: root_pk,
            revoked: false,
            verification_methods: vec![crate::VerificationMethod::derived(
                crate::VerificationMethodId::from_bytes([4; 16]),
                AlgorithmId::derive("ed25519"),
                vec![4; 32],
                crate::operational_key::OperationalPurpose::EnvelopeSign,
                4,
                crate::CustodyPosture::Software,
            )],
            ..Default::default()
        };
        let err = reg
            .retention_boundary()
            .enforce_write(&chain, &hash, Some(&stored_with_4), &doc)
            .unwrap_err();
        assert_eq!(
            err,
            DidRegistryError::Retention(EpochRetentionError::EpochEvicted { epoch: 4 })
        );

        // The same incoming reuse is admitted by a default construction that
        // installs no ledger source: it fabricates no retained epochs, so
        // APPEND_ONLY_LEDGER sees an empty retained set.
        let unreduced = InMemoryDidRegistry::new().with_chain_config(config);
        unreduced
            .retention_boundary()
            .enforce_write(&chain, &hash, Some(&doc), &incoming_reuse)
            .expect("default construction fabricates no retained epochs");
    }

    #[test]
    fn anchor_end_to_end_prune_truncation_rewrite_and_witness_authority() {
        let (reg, chain, _config) =
            configured_registry_with_holder(7, 1, EpochRetentionPolicyId::METHOD_SET_ONLY);
        let root = key(1);
        let root_pk = pubkey(&root);
        let hash = canonical_hash_for_key(&root_pk);
        let identity = did_of(&root_pk);

        let mut records: Vec<EpochRetentionRecord> = Vec::new();
        for epoch in [3u64, 8, 12] {
            let signed = signed_at(
                &records,
                &identity,
                epoch,
                &root,
                format!("fact-{epoch}").as_bytes(),
            );
            reg.append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
                .expect("append");
            records.push(signed.record);
        }

        let witness = TestWitness {
            did: did_of(&pubkey(&key(7))),
            key: key(7),
        };
        // The head record is at epoch 12, so publication before that epoch is
        // refused.
        assert_eq!(
            reg.publish_retention_anchor(&chain, &hash, &witness, 11, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorHeadAheadOfCurrentEpoch {
                    head_epoch: 12,
                    current_epoch: 11,
                }
            ))
        );
        let anchor = reg
            .publish_retention_anchor(&chain, &hash, &witness, 12, &TestEd25519)
            .expect("witness publishes anchor");
        let head = records.last().unwrap();
        assert_eq!(anchor.identity, identity);
        assert_eq!(anchor.head_epoch, 12);
        assert_eq!(anchor.head_record_hash, record_link(head));
        assert_eq!(anchor.record_count, 3);
        assert_eq!(
            anchor.root,
            retention_merkle_root(&records, &identity).unwrap()
        );
        verify_retention_anchor(&anchor, &pubkey(&key(7)), &TestEd25519).unwrap();

        let published = reg.latest_retention_anchor(&hash).unwrap().unwrap();
        assert_eq!(
            published,
            PublishedRetentionAnchor {
                anchor: anchor.clone(),
                published_at_epoch: 12,
            }
        );

        // The complete ledger verifies without an inclusion proof.
        reg.verify_presented_ledger_against_anchor(
            &chain,
            &hash,
            &anchor,
            None,
            &TestEd25519,
            &TestEd25519,
        )
        .expect("complete ledger verifies");

        // Publication cadence: at most one anchor per epoch.
        assert_eq!(
            reg.publish_retention_anchor(&chain, &hash, &witness, 12, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorAlreadyPublishedAtEpoch { epoch: 12 }
            ))
        );

        // A holder cannot mint an anchor for itself: a witness naming the
        // holder's DID is not the chain's authority, and an authority that is
        // the holder is refused when resolved.
        let forged_witness = TestWitness {
            did: identity.clone(),
            key: key(1),
        };
        assert_eq!(
            reg.publish_retention_anchor(&chain, &hash, &forged_witness, 13, &TestEd25519),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::WitnessAuthorityMismatch {
                    expected: did_of(&pubkey(&key(7))),
                    found: identity.clone(),
                }
            ))
        );
        let holder_authority_config = chain_with_authority(
            chain.clone(),
            identity.clone(),
            EpochRetentionPolicyId::METHOD_SET_ONLY,
        );
        assert_eq!(
            resolve_anchor_witness(&reg, &holder_authority_config, &chain, &identity),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::WitnessIsLedgerHolder {
                    identity: identity.clone(),
                }
            ))
        );

        // A policy prune removes from the oldest end, leaves the head intact
        // and verifies through an inclusion proof against the anchor root.
        reg.prune_before(&hash, 8).expect("prune oldest");
        let presented = reg.signed_records(&hash).unwrap();
        assert_eq!(presented.len(), 2);
        assert_eq!(presented[0].record.epoch, 8);
        assert_eq!(presented[1].record.epoch, 12);
        let no_proof = reg
            .verify_presented_ledger_against_anchor(
                &chain,
                &hash,
                &anchor,
                None,
                &TestEd25519,
                &TestEd25519,
            )
            .unwrap_err();
        assert_eq!(
            no_proof,
            DidRegistryError::RetentionLedger(RetentionRecordError::MissingPredecessor {
                epoch: 8
            })
        );
        let full_records: Vec<EpochRetentionRecord> = reg
            .full_prefix_records(&hash)
            .unwrap()
            .into_iter()
            .map(|signed| signed.record)
            .collect();
        assert_eq!(full_records.len(), 3);
        let proof = build_proof(&full_records, &identity, 8).expect("inclusion proof");
        reg.verify_presented_ledger_against_anchor(
            &chain,
            &hash,
            &anchor,
            Some(&proof),
            &TestEd25519,
            &TestEd25519,
        )
        .expect("pruned ledger verifies through the inclusion proof");

        // Pruning never changes the anchor's five signed fields.
        let republished = reg
            .publish_retention_anchor(&chain, &hash, &witness, 13, &TestEd25519)
            .expect("republish after prune");
        assert_eq!(republished.identity, anchor.identity);
        assert_eq!(republished.head_epoch, anchor.head_epoch);
        assert_eq!(republished.head_record_hash, anchor.head_record_hash);
        assert_eq!(republished.record_count, anchor.record_count);
        assert_eq!(republished.root, anchor.root);

        // Truncation removes from the newest end and fails the head check.
        let (truncated, _, _) =
            configured_registry_with_holder(7, 1, EpochRetentionPolicyId::METHOD_SET_ONLY);
        let mut trunc_records: Vec<EpochRetentionRecord> = Vec::new();
        for epoch in [3u64, 8] {
            let signed = signed_at(
                &trunc_records,
                &identity,
                epoch,
                &root,
                format!("fact-{epoch}").as_bytes(),
            );
            truncated
                .append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
                .expect("append");
            trunc_records.push(signed.record);
        }
        assert_eq!(
            truncated.verify_presented_ledger_against_anchor(
                &chain,
                &hash,
                &anchor,
                None,
                &TestEd25519,
                &TestEd25519,
            ),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorHeadEpochMismatch {
                    anchor_epoch: 12,
                    head_epoch: 8,
                }
            ))
        );

        // A whole-chain rewrite re-signed from genesis fails the original
        // witness-signed anchor: root and head link differ.
        let (rewritten, _, _) =
            configured_registry_with_holder(7, 1, EpochRetentionPolicyId::METHOD_SET_ONLY);
        let mut rewrite_records: Vec<EpochRetentionRecord> = Vec::new();
        for epoch in [3u64, 8, 12] {
            let signed = signed_at(
                &rewrite_records,
                &identity,
                epoch,
                &root,
                format!("rewritten-{epoch}").as_bytes(),
            );
            rewritten
                .append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
                .expect("append");
            rewrite_records.push(signed.record);
        }
        assert_ne!(
            retention_merkle_root(&rewrite_records, &identity).unwrap(),
            anchor.root
        );
        assert_eq!(
            rewritten.verify_presented_ledger_against_anchor(
                &chain,
                &hash,
                &anchor,
                None,
                &TestEd25519,
                &TestEd25519,
            ),
            Err(DidRegistryError::RetentionLedger(
                RetentionRecordError::AnchorHeadHashMismatch
            ))
        );
    }

    #[test]
    fn ledger_builder_shares_storage_across_rebuilt_registries() {
        // Rebuilding a registry around the same boundary keeps the same
        // ledger storage; a fresh construction holds an empty ledger and
        // fabricates no epochs.
        let root = key(4);
        let root_pk = pubkey(&root);
        let hash = canonical_hash_for_key(&root_pk);
        let identity = did_of(&root_pk);
        let reg = InMemoryDidRegistry::new();
        let ledger = reg.retention_ledger();
        let signed = signed_at(&[], &identity, 1, &root, b"one");
        reg.append_signed_record(&hash, &signed, &root_pk, &TestEd25519)
            .expect("append");
        let rebuilt = reg.with_retention_boundary(Arc::clone(reg.retention_boundary()));
        assert_eq!(ledger.signed_records(&hash).unwrap(), vec![signed.clone()]);
        assert_eq!(rebuilt.signed_records(&hash).unwrap(), vec![signed]);
        assert!(InMemoryDidRegistry::new()
            .signed_records(&hash)
            .unwrap()
            .is_empty());
    }
}
