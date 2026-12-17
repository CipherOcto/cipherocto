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

use parking_lot::RwLock;

use crate::registry::{
    enforce_epoch_rules, validate_document_write, DidDocument, DidRegistry, DidRegistryError,
    DocumentWriteAuthorization,
};

/// In-memory `DidRegistry` impl. Thread-safe.
///
/// `Send + Sync` via `Arc<RwLock<HashMap>>` pattern (the registry is
/// typically wrapped in `Arc` at consumer boundaries).
#[derive(Default)]
pub struct InMemoryDidRegistry {
    /// Maps canonical 32-byte DID hash → `DidDocument`. Revoked DIDs
    /// remain in the map with `revoked: true` (so re-register fails
    /// per `DidRegistry::register` semantics).
    inner: RwLock<HashMap<[u8; 32], DidDocument>>,
}

impl std::fmt::Debug for InMemoryDidRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let guard = self.inner.read();
        f.debug_struct("InMemoryDidRegistry")
            .field("count", &guard.len())
            .finish_non_exhaustive()
    }
}

impl DidRegistry for InMemoryDidRegistry {
    fn register(
        &self,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        // RFC-0983 §W4 requires every `DidRegistry` implementation, including
        // this one, to enforce the write authorization at the storage boundary.
        // The default `register_in_chain` forwards here, so this is the single
        // enforcement body for the in-memory registry (§W4.1).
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
        guard.insert(canonical_hash, doc);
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

    #[test]
    fn register_resolve_round_trip() {
        let r = InMemoryDidRegistry::default();
        let h = sample_hash(1);
        let d = sample_doc(1);
        register_ok(&r, 1, d.clone());
        let resolved = r.resolve(&h).unwrap();
        assert_eq!(resolved, Some(d));
    }

    #[test]
    fn register_upsert_overwrites_existing() {
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
        assert_eq!(r.resolve(&sample_hash(99)).unwrap(), None);
    }

    #[test]
    fn revoke_marks_resolve_none() {
        let r = InMemoryDidRegistry::default();
        let h = sample_hash(3);
        register_ok(&r, 3, sample_doc(3));
        r.revoke(&sample_key(3)).unwrap();
        // Revoked → indistinguishable from unknown.
        assert_eq!(r.resolve(&h).unwrap(), None);
    }

    #[test]
    fn revoke_unknown_errors() {
        let r = InMemoryDidRegistry::default();
        let err = r.revoke(&sample_key(42)).unwrap_err();
        assert_eq!(err, DidRegistryError::UnknownDid);
    }

    #[test]
    fn register_after_revoke_errors() {
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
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
        let r = InMemoryDidRegistry::default();
        register_ok(&r, 5, sample_doc(5));
        r.revoke(&sample_key(5)).unwrap();
        // Second revoke: row IS still present (just marked revoked), so
        // idempotent semantics — no error.
        r.revoke(&sample_key(5))
            .expect("idempotent revoke of revoked DID must succeed");
    }
}
