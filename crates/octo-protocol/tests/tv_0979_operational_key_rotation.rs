//! RFC-0979 end to end: derive an operational key, publish it, sign with it,
//! rotate it, and watch the DID stay still.
//!
//! The dispatcher's key-binding check and the operational-key derivation
//! landed separately, and nothing joined them: no vector in the tree proves
//! that a key RFC-0979 derives can actually be admitted, or that rotating it
//! retires the old epoch without moving the identity. This file is that
//! vector, and it is the reference for what a node adopting RFC-0979 has to
//! do — derive, publish, sign, rotate.
//!
//! **What this vector does not show.** It demonstrates a document *shape*, not a
//! reachable network publication path. Its registry is an in-memory one that
//! stores whatever document it is handed; `IDENTITY_PUBLISH_METHOD` carries
//! `PublishMethodRequest` to `RegisterHandler::handle_publication`, but no
//! non-test caller constructs a derived method and the resolver node's
//! `write_coordinator` defaults to `None` (RFC-0979 Q5, Q10). With a registry
//! attached a derived key absent from
//! the document is refused as `SignerBinding::Unbound` (or `UnknownIdentity`
//! when the identity has no document); without one the dispatcher returns
//! `SenderSignerMismatch`. The identity-resolver node attaches a registry to its
//! dispatcher; the other three node crates' dispatchers are registry-less, and
//! so is the resolver node's deprecated test-only helper (RFC-0979 Q10). Without
//! a registry the dispatcher admits a key whose own canonical DID equals
//! `from_did`, which is the operational key signing as itself rather than for an
//! identity.
//!
//! The rotated document below holds two methods, which is the whole of
//! `MAX_VERIFICATION_METHODS`: the bound caps retention depth, not rotation
//! count. `register` rewrites `verification_methods` wholesale, and the write
//! boundary now calls `validate_methods` through `validate_document_write` and
//! enforces the epoch rules (`enforce_epoch_rules`), so the document must stay
//! within the bound; the identity retains the most recent retired epoch and the
//! write path refuses a set that exceeds the bound.
//!
//! It also pins the shape R3 needs. R3 says a retired epoch is retained as a
//! record rather than discarded, and that the identity's DID document is where
//! that record lives: the retired epoch stays in `verification_methods` with a
//! `revoked_at`, and its id still names the epoch it was derived under.
//! RFC-0985 §C8 defines the unit of `revoked_at` as an epoch index: a signature
//! by a since-revoked key is valid iff the method's published epoch is strictly
//! less than `revoked_at`. The derived constructors `VerificationMethod::derived`
//! and `ed25519_derived` populate the provenance, but no non-test caller invokes
//! them; a method without provenance is undecidable, and the receiver refuses a
//! revoked method. This vector constructs provenance through `ed25519_derived`
//! and writes a `revoked_at` value read only through `is_revoked()`.

use ed25519_dalek::{Signer, SigningKey};
use octo_ident::did_forms::{canonical_did_from_key, signature_did_from_key};
use octo_ident::operational_key::{derive_operational_key, OperationalPurpose};
use octo_ident::rich_document::{CustodyPosture, VerificationMethod};
use octo_ident::signature_algorithm::VerificationMethodId;
use octo_ident::{DidDocument, DidRegistry, DidRegistryError, DocumentWriteAuthorization, WireDid};
use octo_protocol::authorization::{Authorization, Ed25519SignatureBytes};
use octo_protocol::dispatch::{DispatcherConfig, ReferenceDispatcher, ValidationCache};
use octo_protocol::envelope::{NodeEnvelope, VERSION_TAG_V2};
use octo_protocol::error::{ProtocolError, SignerBinding};
use octo_protocol::payload_kind::IDENTITY_RESOLVE;
use octo_protocol::recipient::RecipientRef;
use octo_protocol::signing::signature_preimage;
use octo_time::wall::ManualClock;

/// A registry that holds documents in memory, keyed the way the trait
/// requires: by the canonical hash of the document's own key.
#[derive(Default)]
struct InMemoryRegistry {
    docs: std::sync::Mutex<std::collections::BTreeMap<[u8; 32], DidDocument>>,
}

impl InMemoryRegistry {
    fn insert(&self, public_key: &[u8; 32], doc: DidDocument) {
        self.docs.lock().unwrap().insert(
            octo_ident::registry::canonical_hash_for_key(public_key),
            doc,
        );
    }
}

impl DidRegistry for InMemoryRegistry {
    fn register(
        &self,
        public_key: &[u8; 32],
        doc: DidDocument,
        authorization: Option<&DocumentWriteAuthorization>,
    ) -> Result<(), DidRegistryError> {
        // The test double enforces the RFC-0983 write authorization like a
        // storage boundary does; the vectors below seed the read path through
        // `insert`, which is not a write method.
        octo_ident::validate_document_write(public_key, &doc, authorization)?;
        self.insert(public_key, doc);
        Ok(())
    }

    fn resolve(&self, canonical_hash: &[u8; 32]) -> Result<Option<DidDocument>, DidRegistryError> {
        Ok(self.docs.lock().unwrap().get(canonical_hash).cloned())
    }

    fn revoke(&self, _public_key: &[u8; 32]) -> Result<(), DidRegistryError> {
        Ok(())
    }

    fn list(&self) -> Result<Vec<DidDocument>, DidRegistryError> {
        Ok(Vec::new())
    }
}

const ROOT_SEED: [u8; 32] = [0x42; 32];
const LOCAL_NODE_ID: [u8; 32] = [0x01; 32];

/// The verification-method id an operational key is published under.
///
/// The epoch is in the id, and that is the point: a retired epoch stays
/// identifiable after it is revoked, which is what would let R3's "retained as a
/// record" be a property of the document rather than a side table — if any
/// non-test path published one: the request travels over
/// `IDENTITY_PUBLISH_METHOD`, but no non-test caller constructs a derived
/// method and the resolver node's `write_coordinator` defaults to `None`.
fn method_id(epoch: u64) -> VerificationMethodId {
    VerificationMethodId::derive(&format!("operational:envelope-sign:{epoch}"))
}

/// Derive an operational key and publish it as a verification method carrying
/// its RFC-0983 §W6 `(purpose, key_epoch)` provenance.
fn operational_method(epoch: u64, revoked_at: Option<u64>) -> VerificationMethod {
    let seed = derive_operational_key(&ROOT_SEED, epoch, OperationalPurpose::EnvelopeSign)
        .expect("the derivation succeeds");
    let public_key = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
    let mut method = VerificationMethod::ed25519_derived(
        method_id(epoch),
        public_key,
        OperationalPurpose::EnvelopeSign,
        epoch,
        CustodyPosture::Software,
    );
    method.revoked_at = revoked_at;
    method
}

fn envelope_signed_by(
    identity_key: &[u8; 32],
    signer_seed: &[u8; 32],
    nonce: [u8; 32],
) -> NodeEnvelope {
    let signer = SigningKey::from_bytes(signer_seed);
    let from_did = canonical_did_from_key(identity_key);
    let signer_did = signature_did_from_key(&signer.verifying_key().to_bytes());
    let payload = vec![0x01, 0x02, 0x03];
    let mut env = NodeEnvelope::build(
        from_did,
        RecipientRef::Direct(LOCAL_NODE_ID),
        IDENTITY_RESOLVE,
        payload.clone(),
        vec![],
        nonce,
        1_735_689_600_000,
        VERSION_TAG_V2,
    )
    .expect("the envelope builds");
    let preimage = signature_preimage(&env.envelope_id, env.from_did.as_str(), &payload);
    env.authorization = vec![Authorization::Signature {
        signer_did,
        sig: Ed25519SignatureBytes::from_signature(&signer.sign(preimage.as_ref())),
    }];
    env
}

fn dispatcher_with(registry: InMemoryRegistry) -> ReferenceDispatcher {
    ReferenceDispatcher::new(
        ValidationCache::new(),
        Box::new(ManualClock::new(1_735_689_500_000)),
        // A dispatcher with no node id refuses every envelope (RFC-0875 Rule
        // G5.12); these vectors exercise check 10, so the node id is set and
        // the envelope is addressed to it.
        #[allow(deprecated)]
        DispatcherConfig::permissive().with_node_id(LOCAL_NODE_ID),
    )
    .with_key_registry(std::sync::Arc::new(registry))
}

fn root_public_key() -> [u8; 32] {
    SigningKey::from_bytes(&ROOT_SEED)
        .verifying_key()
        .to_bytes()
}

/// TV-0979-E1 — a derived operational key, published in the identity's
/// document, is admitted; the root key is not.
#[test]
fn a_published_operational_key_signs_and_the_root_key_does_not() {
    let root_pk = root_public_key();
    let registry = InMemoryRegistry::default();
    registry.insert(
        &root_pk,
        DidDocument {
            public_key: root_pk,
            verification_methods: vec![operational_method(1, None)],
            ..DidDocument::default()
        },
    );
    let dispatcher = dispatcher_with(registry);

    let operational_seed =
        derive_operational_key(&ROOT_SEED, 1, OperationalPurpose::EnvelopeSign).unwrap();
    dispatcher
        .verify_all(&envelope_signed_by(&root_pk, &operational_seed, [0x01; 32]))
        .expect("an operational key published in the document is admitted");

    let err = dispatcher
        .verify_all(&envelope_signed_by(&root_pk, &ROOT_SEED, [0x02; 32]))
        .unwrap_err();
    assert!(
        matches!(
            err,
            ProtocolError::SignerNotBound {
                binding: SignerBinding::RootKey,
                ..
            }
        ),
        "the root key must not sign envelopes, got {err:?}"
    );
}

/// TV-0979-E2 — rotating retires the old epoch without moving the identity.
///
/// The retired epoch stays in the document with a `revoked_at`, so the record
/// of it survives; a signature under it is refused, and the new epoch is
/// admitted. The DID is the same string before and after, because the
/// canonical hash covers the root and nothing else.
#[test]
fn rotating_retires_the_old_epoch_and_leaves_the_did_still() {
    let root_pk = root_public_key();
    let did_before: WireDid = canonical_did_from_key(&root_pk);

    let epoch_one_seed =
        derive_operational_key(&ROOT_SEED, 1, OperationalPurpose::EnvelopeSign).unwrap();
    let epoch_two_seed =
        derive_operational_key(&ROOT_SEED, 2, OperationalPurpose::EnvelopeSign).unwrap();
    assert_ne!(
        epoch_one_seed, epoch_two_seed,
        "a different epoch derives a different key"
    );

    // Before rotation: epoch 1 is the published key and it signs.
    let before = InMemoryRegistry::default();
    before.insert(
        &root_pk,
        DidDocument {
            public_key: root_pk,
            verification_methods: vec![operational_method(1, None)],
            ..DidDocument::default()
        },
    );
    dispatcher_with(before)
        .verify_all(&envelope_signed_by(&root_pk, &epoch_one_seed, [0x03; 32]))
        .expect("epoch 1 signs before the rotation");

    // After rotation: epoch 1 is retired and retained, epoch 2 is published.
    let rotated_document = DidDocument {
        public_key: root_pk,
        verification_methods: vec![
            operational_method(1, Some(1_735_689_000)),
            operational_method(2, None),
        ],
        ..DidDocument::default()
    };
    let rotated = InMemoryRegistry::default();
    rotated.insert(&root_pk, rotated_document.clone());
    let rotated_dispatcher = dispatcher_with(rotated);

    let err = rotated_dispatcher
        .verify_all(&envelope_signed_by(&root_pk, &epoch_one_seed, [0x04; 32]))
        .unwrap_err();
    assert!(
        matches!(
            err,
            ProtocolError::SignerNotBound {
                binding: SignerBinding::RevokedMethod,
                ..
            }
        ),
        "a retired epoch is refused, got {err:?}"
    );

    rotated_dispatcher
        .verify_all(&envelope_signed_by(&root_pk, &epoch_two_seed, [0x05; 32]))
        .expect("the new epoch is admitted");

    // The identity did not move, and the retired epoch is a record rather than
    // a deletion.
    assert_eq!(canonical_did_from_key(&root_pk), did_before);
    assert_eq!(rotated_document.public_key, root_pk);
    assert_eq!(
        rotated_document.verification_methods.len(),
        2,
        "the retired epoch is retained, not dropped"
    );
    assert!(rotated_document.verification_methods[0]
        .revoked_at
        .is_some());
    assert!(rotated_document.verification_methods[1]
        .revoked_at
        .is_none());
}

/// RFC-0983 §W8 — a published method whose provenance names a purpose other
/// than `envelope-sign` is refused with `SignerBinding::WrongPurpose`.
#[test]
fn a_key_agreement_method_is_not_admitted_as_an_envelope_signer() {
    let root_pk = root_public_key();
    let seed = derive_operational_key(&ROOT_SEED, 1, OperationalPurpose::KeyAgreement)
        .expect("the derivation succeeds");
    let public_key = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
    let method = VerificationMethod::ed25519_derived(
        VerificationMethodId::derive("operational:key-agreement:1"),
        public_key,
        OperationalPurpose::KeyAgreement,
        1,
        CustodyPosture::Software,
    );
    let registry = InMemoryRegistry::default();
    registry.insert(
        &root_pk,
        DidDocument {
            public_key: root_pk,
            verification_methods: vec![method],
            ..DidDocument::default()
        },
    );

    let err = dispatcher_with(registry)
        .verify_all(&envelope_signed_by(&root_pk, &seed, [0x06; 32]))
        .unwrap_err();
    assert!(
        matches!(
            err,
            ProtocolError::SignerNotBound {
                binding: SignerBinding::WrongPurpose,
                ..
            }
        ),
        "a key-agreement method must be refused for envelope signing, got {err:?}"
    );
}
