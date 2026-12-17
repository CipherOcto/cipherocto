//! `DidRegistry` trait — DID document storage substrate (RFC-0010 + v1.5).
//!
//! Maps a canonical 32-byte DID hash (`RawDid::hash`, NOT the `WireDid`
//! typed wrapper — see `docs/architecture/design-principles.md` §Stable
//! Abstractions Principle) to a `DidDocument` (public_key + revoked flag
//! + v1.5 rich surface).
//!
//! ## Multi-chain namespacing (RFC-0010 + mission 0010-f2-registry-namespacing)
//!
//! The trait gains two ADDITIVE methods (`register_in_chain` +
//! `resolve_in_chain`) with default impls that forward to the
//! single-chain `register` / `resolve`. This preserves Layer B
//! back-compat per `docs/architecture/design-principles.md` §Stable
//! Abstractions Principle — existing impls (`InMemoryDidRegistry`)
//! continue to compile unchanged. Production storage
//! (`StoolapDidRegistry` in `crates/octo-ident-storage/src/did_registry.rs`)
//! overrides both methods with chain-aware SQL that filters on the
//! `chain_id` BLOB column.
//!
//! ## Why raw byte slices (not typed `WireDid`)
//!
//! This trait lives in `octo-ident` (Layer B). The `StoolapDidRegistry`
//! impl lives in `octo-ident-storage` (Layer B), which depends on
//! `octo-ident` — so the dependency direction is one-way and the trait
//! cannot depend on the impl. Having the trait accept raw byte slices
//! (instead of typed `WireDid`) keeps that direction: the impl already
//! needs the raw 32-byte hash, and the consumer
//! (`octo-identity-resolver-node`) takes the trait as `Arc<dyn DidRegistry>`
//! and never names the concrete impl. Same pattern as `StoolapSpendLedger`
//! (`crates/quota-router-storage/src/stoolap_spend_ledger.rs`).
//!
//! ## Layer discipline
//!
//! Per `docs/architecture/design-principles.md` §Layer A/B/C/D/E:
//! - `octo-ident` (Layer B) — trait + `InMemoryDidRegistry` test impl
//! - `octo-ident-storage` (Layer B) — `StoolapDidRegistry`
//! - `octo-identity-resolver-node` (Layer C) — consumer only; NO dep on
//!   `octo-ident-storage` (registry injected via `Arc<dyn DidRegistry>`)
//!
//! ## RFC-0010 (additive on v1.3)
//!
//! v1.5 extends `DidDocument` with the W3C DID Core 1.0 surface:
//! service endpoints, controller refs, verification methods, capability
//! delegations. v1.3 docs (public_key + revoked only) remain backward
//! compatible because all new fields default to empty `Vec`s.
//!
//! ## Out of scope (deferred to future RFCs)
//!
//! - Cross-instance write coordination (F7) — RFC-0862 amendment (separate mission)
//! - `ResolverBackend` typed view — landed in `crate::resolver_backend`
//!   (mission 0871b-cross-node-forwarding AC-1); consumer is
//!   `octo-identity-resolver-node` Layer C.
//! - Multi-chain DID resolution (F2) — RFC-0010 §Future Work
//! - `StoolapDidRegistry` schema migration v009/v010 (rich-document JSON columns) — separate mission
//! - `canonical_hash` over rich fields — currently hashes only the stable
//!   `(public_key, revoked)` tuple so adding service endpoints doesn't
//!   shift the DID identity (W3C DID Core 1.0 invariant: identity ≠
//!   document content).

#![forbid(unsafe_code)]

use thiserror::Error;

use crate::derived_identity::{
    document_write_context, document_write_purpose, resolve_actor, IdentityError, IdentityProof,
};
use crate::operational_key::OperationalPurpose;
use crate::rich_document::{
    CapabilityDelegation, ControllerReference, ServiceEndpoint, VerificationMethod,
    MAX_PUBLIC_KEY_LEN, MAX_VERIFICATION_METHODS,
};

/// DID document — the canonical storage record for a registered DID.
///
/// Per RFC-0010 §Data Structures, the document carries:
/// - the MVP `public_key` + `revoked` flag (v1.3)
/// - `service_endpoints` (typed `Vec<ServiceEndpoint>`)
/// - `controllers` (typed `Vec<ControllerReference>`)
/// - `verification_methods` (typed `Vec<VerificationMethod>`)
/// - `capability_delegations` (typed `Vec<CapabilityDelegation>`)
///
/// `Copy` + `Hash` were DROPPED in v1.5 because `Vec` is neither. All
/// construction sites that previously wrote `DidDocument { public_key, revoked }`
/// continue to work because new fields default to empty `Vec`s.
///
/// ## Canonical identity
///
/// Per W3C DID Core 1.0 invariant "DID identity ≠ DID document content",
/// `canonical_hash` (in `octo-ident::write_coordinator`) hashes only the
/// stable `(public_key, revoked)` tuple. Adding service endpoints or
/// verification methods does NOT shift the DID identity — those are
/// document updates, not DID regenerations.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct DidDocument {
    /// 32-byte Ed25519 public key bound to the DID.
    pub public_key: [u8; 32],
    /// True when the DID has been revoked; resolve() returns `Ok(None)`
    /// for revoked DIDs (fail-closed semantics per RFC-0010 §Storage
    /// Extension §Compatibility).
    pub revoked: bool,
    /// v1.5: typed service endpoints for resolver discovery.
    /// Bounded by [`MAX_SERVICE_ENDPOINTS`](crate::rich_document::MAX_SERVICE_ENDPOINTS).
    pub service_endpoints: Vec<ServiceEndpoint>,
    /// v1.5: typed controller references for hierarchical delegation.
    /// Bounded by [`MAX_CONTROLLERS`](crate::rich_document::MAX_CONTROLLERS).
    pub controllers: Vec<ControllerReference>,
    /// v1.5: typed verification methods for multi-key DID.
    /// Bounded by [`MAX_VERIFICATION_METHODS`](crate::rich_document::MAX_VERIFICATION_METHODS).
    pub verification_methods: Vec<VerificationMethod>,
    /// v1.5: typed capability delegation hashes.
    /// Bounded by [`MAX_CAPABILITY_DELEGATIONS`](crate::rich_document::MAX_CAPABILITY_DELEGATIONS).
    pub capability_delegations: Vec<CapabilityDelegation>,
}

/// The registry's key for an identity: the canonical hash **derived** from
/// the identity's key.
///
/// RFC-0975 Rule G1: an identity is derived, never asserted. The
/// registry's row is keyed by this value, and it is computed from the
/// key rather than supplied beside it — so a caller cannot file a
/// record under a spelling, because a caller cannot supply one.
///
/// The other accepted shape is RFC-0010's cutover placeholder, where the
/// key field carries the hash itself. That shape is a **stored** row's
/// shape, not a write path's: the artifacts' migration (RFC-0975
/// Phase 2) rewrites such a row onto the derived key, and the write
/// path has no reason to produce one.
#[must_use]
pub fn canonical_hash_for_key(public_key: &[u8; 32]) -> [u8; 32] {
    use crate::DidCodec;
    crate::CanonicalCodec::mint(public_key).hash
}

/// Whether a `(canonical_hash, public_key)` pair is one an implementation
/// of [`DidRegistry`] MUST accept (RFC-0873 Rule F7 / A5).
///
/// The pair is accepted when the hash is the mint of the key, or when the
/// key field carries the hash itself — RFC-0010's cutover placeholder
/// shape, which the identity resolver node's registration path still
/// produces.
#[must_use]
pub fn hash_key_pair_is_consistent(canonical_hash: &[u8; 32], public_key: &[u8; 32]) -> bool {
    use crate::DidCodec;
    canonical_hash == public_key || crate::CanonicalCodec::mint(public_key).hash == *canonical_hash
}

/// The authorization a write to a DID document carries (RFC-0983).
///
/// A document-content write's root-key proof over the document being written.
/// It travels with the write and is verified at the storage boundary; it is
/// never stored in the document (§W2). The purpose is not a field: the write
/// path supplies [`document_write_purpose`](crate::derived_identity::document_write_purpose)
/// itself (§W3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentWriteAuthorization {
    /// The root key's proof over the document being written.
    pub proof: IdentityProof,
}

/// A verification-method set that failed write-time validation (RFC-0983 §W5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum MethodSetViolation {
    /// More methods than `MAX_VERIFICATION_METHODS`.
    #[error("verification_methods carries more entries than allowed, over the MAX_VERIFICATION_METHODS bound")]
    TooManyMethods,
    /// A public key is empty or over `MAX_PUBLIC_KEY_LEN`.
    #[error("verification method public key is empty or over the MAX_PUBLIC_KEY_LEN ceiling")]
    EmptyOrOversizeKey,
    /// Two methods share one id.
    #[error("verification method id is not unique within the document")]
    DuplicateId,
    /// A method carries the document's root public key.
    #[error("verification method duplicates the document's root public key")]
    RootKeyDuplicated,
    /// A method carries `RESERVED_EPOCH` in `revoked_at` or `derivation.key_epoch`.
    #[error("verification method carries RESERVED_EPOCH in an epoch field")]
    ReservedEpoch,
}

/// An epoch rule a document write violated (RFC-0983 §W7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum EpochRule {
    /// E1 — two incoming methods carry the same `(purpose, key_epoch)`.
    #[error("two verification methods carry the same derivation purpose and epoch")]
    DuplicateEpoch,
    /// E2 — the highest incoming epoch regresses below the stored highest.
    #[error("the incoming highest derivation epoch regresses below the stored highest")]
    Regression,
    /// E3 — an incoming unrevoked method resurrects a stored revoked epoch.
    #[error("an incoming unrevoked method resurrects a stored revoked derivation epoch")]
    Resurrection,
}

/// Errors returned by `DidRegistry` operations.
///
/// All implementations (in-memory + production) MUST return only these
/// variants; storage-backend-specific error strings are tunneled via
/// `Storage(String)`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DidRegistryError {
    /// `register` called for a DID that was previously revoked.
    /// Registration after revocation is rejected (fail-closed per
    /// RFC-0010 §Compatibility).
    #[error("cannot re-register revoked DID")]
    AlreadyRevoked,

    /// `revoke` called for a DID that has no record (not registered).
    #[error("unknown DID: not registered")]
    UnknownDid,

    /// The canonical hash does not match the mint of the document's public
    /// key (RFC-0873 Rule F7 / A5). A registry that stores both a canonical
    /// hash and the key behind it MUST verify the pair on write: without the
    /// check one key can be registered under two identities.
    #[error("canonical hash does not match the mint of the stored public key")]
    HashMismatch,

    /// The write's authorization was refused; `public_key` names the identity
    /// and `cause` names the proof-side check (RFC-0983 §Error Handling).
    #[error("write authorization refused for {public_key:?}: {cause}")]
    Authorization {
        /// The root key the write named.
        public_key: [u8; 32],
        /// The proof-side check that refused.
        cause: IdentityError,
    },

    /// The verification-method set failed validation (RFC-0983 §W5).
    #[error("verification method set refused for {public_key:?}: {violation}")]
    InvalidMethodSet {
        /// The root key the write named.
        public_key: [u8; 32],
        /// The method-set check that refused.
        violation: MethodSetViolation,
    },

    /// An epoch rule was violated (RFC-0983 §W7).
    #[error("epoch rule violated for {public_key:?}: {rule}")]
    EpochViolation {
        /// The root key the write named.
        public_key: [u8; 32],
        /// The epoch rule that refused.
        rule: EpochRule,
    },

    /// Underlying storage failure (e.g. Stoolap error).
    #[error("storage error: {0}")]
    Storage(String),
}

/// Validate a verification-method set before it is persisted (RFC-0983 §W5).
///
/// The checks are: count ≤ `MAX_VERIFICATION_METHODS`; each key non-empty and
/// ≤ `MAX_PUBLIC_KEY_LEN`; each `id` unique within the document; no method
/// carries the document's root `public_key`; and no `revoked_at` or
/// `derivation.key_epoch` equals `RESERVED_EPOCH`.
///
/// # Errors
/// The first [`MethodSetViolation`] encountered.
pub fn validate_methods(
    public_key: &[u8; 32],
    methods: &[VerificationMethod],
) -> Result<(), MethodSetViolation> {
    if methods.len() > MAX_VERIFICATION_METHODS {
        return Err(MethodSetViolation::TooManyMethods);
    }
    let mut ids = std::collections::BTreeSet::new();
    for method in methods {
        if method.public_key.is_empty() || method.public_key.len() > MAX_PUBLIC_KEY_LEN {
            return Err(MethodSetViolation::EmptyOrOversizeKey);
        }
        if !ids.insert(method.id) {
            return Err(MethodSetViolation::DuplicateId);
        }
        if method.public_key.as_slice() == public_key.as_slice() {
            return Err(MethodSetViolation::RootKeyDuplicated);
        }
        if method.validate_epochs().is_err() {
            return Err(MethodSetViolation::ReservedEpoch);
        }
    }
    Ok(())
}

/// Enforce RFC-0983 §W7's epoch rules E1, E2 and E3.
///
/// `stored` is the document in the write's own chain namespace; `incoming` is
/// the document being written. A purpose with no incoming or no stored methods
/// makes E2 vacuous, and E1/E3 are vacuously false on an empty incoming set.
///
/// # Errors
/// The first [`EpochRule`] violated.
pub fn enforce_epoch_rules(
    stored: Option<&DidDocument>,
    incoming: &DidDocument,
) -> Result<(), EpochRule> {
    let entries = |doc: &DidDocument| -> Vec<(OperationalPurpose, u64, bool)> {
        doc.verification_methods
            .iter()
            .filter_map(|method| {
                method.derivation.map(|provenance| {
                    (
                        provenance.purpose,
                        provenance.key_epoch,
                        method.revoked_at.is_some(),
                    )
                })
            })
            .collect()
    };
    let incoming_entries = entries(incoming);
    let stored_entries = stored.map(entries).unwrap_or_default();

    // E1 — no duplicate (purpose, key_epoch) in the incoming document.
    for (i, (purpose_a, epoch_a, _)) in incoming_entries.iter().enumerate() {
        for (purpose_b, epoch_b, _) in incoming_entries.iter().skip(i + 1) {
            if purpose_a == purpose_b && epoch_a == epoch_b {
                return Err(EpochRule::DuplicateEpoch);
            }
        }
    }

    // E3 — no resurrection of a stored revoked (purpose, epoch).
    for (purpose, epoch, revoked) in &incoming_entries {
        if !revoked
            && stored_entries
                .iter()
                .any(|(sp, se, srevoked)| sp == purpose && se == epoch && *srevoked)
        {
            return Err(EpochRule::Resurrection);
        }
    }

    // E2 — no regression: max(incoming(P)) < max(stored(P)).
    for purpose in incoming_entries.iter().map(|(p, _, _)| *p) {
        let max_incoming = incoming_entries
            .iter()
            .filter(|(p, _, _)| *p == purpose)
            .map(|(_, epoch, _)| *epoch)
            .max();
        let max_stored = stored_entries
            .iter()
            .filter(|(p, _, _)| *p == purpose)
            .map(|(_, epoch, _)| *epoch)
            .max();
        if let (Some(max_incoming), Some(max_stored)) = (max_incoming, max_stored) {
            if max_incoming < max_stored {
                return Err(EpochRule::Regression);
            }
        }
    }
    Ok(())
}

/// The shared enforcement body for a document-content write (RFC-0983 §W1,
/// §W3, §W4, §W5).
///
/// Verifies the authorization, requires the document's key to be the key
/// passed, resolves the root actor under the mandated `document_write_purpose`
/// and validates the method set. Both write methods of every `DidRegistry`
/// implementation call this before persisting; epoch rules E1–E3 are enforced
/// separately against the stored document for the write's chain namespace.
///
/// # Errors
/// - `Authorization` when the proof is absent or fails verification.
/// - `HashMismatch` when the document belongs to another key.
/// - `InvalidMethodSet` when the method set fails §W5.
pub fn validate_document_write(
    public_key: &[u8; 32],
    doc: &DidDocument,
    authorization: Option<&DocumentWriteAuthorization>,
) -> Result<(), DidRegistryError> {
    let Some(authorization) = authorization else {
        return Err(DidRegistryError::Authorization {
            public_key: *public_key,
            cause: IdentityError::NoProofSupplied,
        });
    };
    if doc.public_key != *public_key {
        return Err(DidRegistryError::HashMismatch);
    }
    let context = document_write_context(doc);
    let purpose = document_write_purpose();
    resolve_actor(doc.public_key, &purpose, &context, &authorization.proof).map_err(|cause| {
        DidRegistryError::Authorization {
            public_key: *public_key,
            cause,
        }
    })?;
    validate_methods(public_key, &doc.verification_methods).map_err(|violation| {
        DidRegistryError::InvalidMethodSet {
            public_key: *public_key,
            violation,
        }
    })?;
    Ok(())
}

/// Trait for DID document storage.
///
/// All methods are `&self` + `Send + Sync` (the trait is dyn-compatible
/// via `Arc<dyn DidRegistry>` injection at consumer boundaries).
///
/// The `canonical_hash` parameter is the decoded 32-byte `RawDid::hash`
/// — NOT the wire form `WireDid`. Consumers convert at the boundary
/// (`WireDid` → `RawDid::hash` via `CanonicalCodec::wire_to_raw`).
pub trait DidRegistry: Send + Sync + 'static {
    /// Register or upsert a `DidDocument` for `canonical_hash`.
    ///
    /// Upsert semantics: if a record already exists (and is NOT revoked),
    /// the existing `DidDocument` is replaced with the new one. If the
    /// record exists but IS revoked, returns `Err(AlreadyRevoked)`
    /// (fail-closed: re-registration post-revocation requires explicit
    /// amendment — out of scope for v1.3).
    ///
    /// The `canonical_hash` MUST be the mint of `doc.public_key`
    /// (`CanonicalCodec::mint(&doc.public_key).hash`). An implementation
    /// MUST reject a pair that does not satisfy this (RFC-0873 Rule F7).
    ///
    /// **The placeholder exception.** RFC-0010's cutover left a second
    /// accepted pair: `doc.public_key == canonical_hash`, where the
    /// "public key" field carries the canonical hash itself. The identity
    /// resolver node's registration path and its byte-exactness test vector
    /// depend on that shape, so it stays accepted. The exception does not
    /// weaken Rule F7's property — one key still resolves to at most one
    /// hash — it only adds the placeholder's second spelling.
    ///
    /// # Errors
    /// - `DidRegistryError::AlreadyRevoked` if existing record is revoked.
    /// - `DidRegistryError::HashMismatch` if the hash is not the mint of the
    ///   document's public key.
    /// - `DidRegistryError::Storage` on underlying storage failure.
    ///
    /// The write path takes the **key**, and the row's key is derived
    /// from it (RFC-0975 Rule G1). A caller cannot file a record under
    /// a spelling, because a caller cannot supply one.
    ///
    /// The document's own key must be the key passed: the record is the
    /// key's document, and a document that belongs to another key is
    /// refused (RFC-0873 Rule F7 / A5).
    ///
    /// # Errors
    /// - `DidRegistryError::HashMismatch` if the document's key is not
    ///   the key passed.
    /// - `DidRegistryError::AlreadyRevoked` if a revoked record exists.
    /// - `DidRegistryError::Storage` on underlying storage failure.
    /// # Errors (RFC-0983)
    /// - `DidRegistryError::Authorization` if `authorization` is absent or the
    ///   root-key proof fails verification under `document_write_purpose()`.
    /// - `DidRegistryError::InvalidMethodSet` if the method set fails §W5.
    /// - `DidRegistryError::EpochViolation` if E1, E2 or E3 is violated.
    fn register(
        &self,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError>;

    /// Resolve a `canonical_hash` to its `DidDocument`.
    ///
    /// Returns `Ok(None)` for unknown DIDs (not registered) AND for
    /// revoked DIDs (fail-closed: revoked DIDs are indistinguishable
    /// from unregistered DIDs to consumers).
    ///
    /// # Errors
    /// - `DidRegistryError::Storage` on underlying storage failure.
    fn resolve(&self, canonical_hash: &[u8; 32]) -> Result<Option<DidDocument>, DidRegistryError>;

    /// Mark a `canonical_hash` as revoked.
    ///
    /// Idempotent: revoking an already-revoked DID is a no-op (returns
    /// `Ok(())`). Revoking an unknown DID returns `Err(UnknownDid)`.
    ///
    /// Revoke an identity.
    ///
    /// The **key** is taken, and the row it names is derived from it
    /// (RFC-0975 Rule P3 and Rule G1), so the binding is discharged at
    /// the boundary that **stores** the record and not only in the
    /// handler above it. One key cannot be revoked under another
    /// identity's spelling, because there is no spelling to supply.
    ///
    /// # Errors
    /// - `DidRegistryError::UnknownDid` if no record exists.
    /// - `DidRegistryError::Storage` on underlying storage failure.
    fn revoke(&self, public_key: &[u8; 32]) -> Result<(), DidRegistryError>;

    /// List all active (non-revoked) DID documents.
    ///
    /// Returns documents sorted by `canonical_hash` ascending for
    /// deterministic iteration (RFC-0010 §Determinism Requirements).
    /// Revoked documents are filtered out — the trait surfaces only
    /// the active view.
    ///
    /// # Errors
    /// - `DidRegistryError::Storage` on underlying storage failure.
    fn list(&self) -> Result<Vec<DidDocument>, DidRegistryError>;

    /// Register a DID on an explicit chain namespace (RFC-0010).
    ///
    /// Default impl forwards to `register` (single-chain mode) for
    /// back-compat with existing `DidRegistry` impls. Production
    /// storage overrides this with chain-aware SQL.
    ///
    /// # Errors
    /// - `DidRegistryError::AlreadyRevoked` if existing record on
    ///   the same chain is revoked.
    /// - `DidRegistryError::Storage` on underlying storage failure.
    fn register_in_chain(
        &self,
        _chain_id: &crate::chain::ChainId,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        self.register(public_key, doc, authorization)
    }

    /// Resolve a DID on an explicit chain namespace (RFC-0010).
    ///
    /// Default impl forwards to `resolve` (single-chain mode) for
    /// back-compat with existing `DidRegistry` impls. Production
    /// storage overrides this with chain-aware SQL.
    ///
    /// Returns `Ok(None)` for unknown DIDs (not registered on the
    /// given chain) AND for revoked DIDs.
    ///
    /// # Errors
    /// - `DidRegistryError::Storage` on underlying storage failure.
    fn resolve_in_chain(
        &self,
        _chain_id: &crate::chain::ChainId,
        canonical_hash: &[u8; 32],
    ) -> Result<Option<DidDocument>, DidRegistryError> {
        self.resolve(canonical_hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rich_document::{CustodyPosture, OperationalKeyProvenance};
    use crate::signature_algorithm::{AlgorithmId, VerificationMethodId};

    fn root_key() -> [u8; 32] {
        [0x01; 32]
    }

    fn method(
        id_seed: u8,
        public_key: Vec<u8>,
        revoked_at: Option<u64>,
        provenance: Option<(OperationalPurpose, u64)>,
    ) -> VerificationMethod {
        VerificationMethod {
            id: VerificationMethodId::from_bytes([id_seed; 16]),
            algorithm_id: AlgorithmId::derive("ed25519"),
            public_key,
            revoked_at,
            derivation: provenance
                .map(|(purpose, key_epoch)| OperationalKeyProvenance { purpose, key_epoch }),
            custody: CustodyPosture::Software,
        }
    }

    fn ok_method(id_seed: u8) -> VerificationMethod {
        method(id_seed, vec![id_seed; 32], None, None)
    }

    fn doc_with(methods: Vec<VerificationMethod>) -> DidDocument {
        DidDocument {
            public_key: root_key(),
            revoked: false,
            verification_methods: methods,
            ..Default::default()
        }
    }

    // ---------------------------------------------------------------------
    // RFC-0983 §W5 — method-set validation on the write path.
    // ---------------------------------------------------------------------

    #[test]
    fn validate_methods_accepts_a_well_formed_set() {
        assert_eq!(
            validate_methods(&root_key(), &[ok_method(2), ok_method(3)]),
            Ok(())
        );
        assert_eq!(validate_methods(&root_key(), &[]), Ok(()));
    }

    #[test]
    fn validate_methods_refuses_too_many_methods() {
        let methods = vec![ok_method(2), ok_method(3), ok_method(4)];
        assert_eq!(
            validate_methods(&root_key(), &methods),
            Err(MethodSetViolation::TooManyMethods)
        );
    }

    #[test]
    fn validate_methods_refuses_an_empty_or_oversize_key() {
        for public_key in [Vec::new(), vec![0xAB; MAX_PUBLIC_KEY_LEN + 1]] {
            assert_eq!(
                validate_methods(&root_key(), &[method(2, public_key, None, None)]),
                Err(MethodSetViolation::EmptyOrOversizeKey)
            );
        }
    }

    #[test]
    fn validate_methods_refuses_a_duplicate_id() {
        let methods = vec![
            method(2, vec![0x02; 32], None, None),
            method(2, vec![0x03; 32], None, None),
        ];
        assert_eq!(
            validate_methods(&root_key(), &methods),
            Err(MethodSetViolation::DuplicateId)
        );
    }

    #[test]
    fn validate_methods_refuses_the_root_key_as_a_method() {
        let methods = vec![method(2, root_key().to_vec(), None, None)];
        assert_eq!(
            validate_methods(&root_key(), &methods),
            Err(MethodSetViolation::RootKeyDuplicated)
        );
    }

    #[test]
    fn validate_methods_refuses_the_reserved_epoch() {
        let reserved = octo_time::epoch::RESERVED_EPOCH;
        // In `revoked_at`.
        assert_eq!(
            validate_methods(
                &root_key(),
                &[method(2, vec![0x02; 32], Some(reserved), None)]
            ),
            Err(MethodSetViolation::ReservedEpoch)
        );
        // In `derivation.key_epoch`.
        assert_eq!(
            validate_methods(
                &root_key(),
                &[method(
                    2,
                    vec![0x02; 32],
                    None,
                    Some((OperationalPurpose::EnvelopeSign, reserved))
                )]
            ),
            Err(MethodSetViolation::ReservedEpoch)
        );
    }

    // ---------------------------------------------------------------------
    // RFC-0983 §W7 — epoch rules E1, E2 and E3.
    // ---------------------------------------------------------------------

    fn derived_method(id_seed: u8, purpose: OperationalPurpose, epoch: u64) -> VerificationMethod {
        method(id_seed, vec![id_seed; 32], None, Some((purpose, epoch)))
    }

    #[test]
    fn epoch_rule_e1_refuses_a_duplicate_epoch() {
        let incoming = doc_with(vec![
            derived_method(2, OperationalPurpose::EnvelopeSign, 4),
            derived_method(3, OperationalPurpose::EnvelopeSign, 4),
        ]);
        assert_eq!(
            enforce_epoch_rules(None, &incoming),
            Err(EpochRule::DuplicateEpoch)
        );
        // A duplicate id is not the same check: the two methods carry distinct
        // ids here, so E1 is what fires.
    }

    #[test]
    fn epoch_rule_e2_refuses_a_regression() {
        let stored = doc_with(vec![derived_method(2, OperationalPurpose::EnvelopeSign, 5)]);
        let incoming = doc_with(vec![derived_method(3, OperationalPurpose::EnvelopeSign, 3)]);
        assert_eq!(
            enforce_epoch_rules(Some(&stored), &incoming),
            Err(EpochRule::Regression)
        );
    }

    #[test]
    fn epoch_rule_e3_refuses_a_resurrection() {
        let mut revoked = derived_method(2, OperationalPurpose::EnvelopeSign, 2);
        revoked.revoked_at = Some(3);
        let stored = doc_with(vec![revoked]);
        let incoming = doc_with(vec![derived_method(3, OperationalPurpose::EnvelopeSign, 2)]);
        assert_eq!(
            enforce_epoch_rules(Some(&stored), &incoming),
            Err(EpochRule::Resurrection)
        );
    }

    #[test]
    fn epoch_rules_are_vacuous_on_an_empty_set_or_first_write() {
        // A first write has no stored document; any well-formed incoming set
        // is accepted (subject to E1, which is checked over the set itself).
        let incoming = doc_with(vec![derived_method(2, OperationalPurpose::EnvelopeSign, 1)]);
        assert_eq!(enforce_epoch_rules(None, &incoming), Ok(()));

        // A write that omits every method publishes nothing for any purpose,
        // so E2 refuses nothing even when the stored document has a later
        // epoch.
        let stored = doc_with(vec![derived_method(2, OperationalPurpose::EnvelopeSign, 9)]);
        let empty = doc_with(Vec::new());
        assert_eq!(enforce_epoch_rules(Some(&stored), &empty), Ok(()));
    }

    #[test]
    fn epoch_rules_are_scoped_per_purpose() {
        let stored = doc_with(vec![derived_method(2, OperationalPurpose::EnvelopeSign, 9)]);
        let incoming = doc_with(vec![derived_method(3, OperationalPurpose::KeyAgreement, 1)]);
        assert_eq!(enforce_epoch_rules(Some(&stored), &incoming), Ok(()));
    }
}
