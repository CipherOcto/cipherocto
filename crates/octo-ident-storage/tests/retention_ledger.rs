//! RFC-0985 §C7 persistent retention ledger and witness-signed anchors over
//! the Stoolap registry (missions 0985-retention-ledger-storage and
//! 0985-the-retention-anchor).
//!
//! Proves persistence across a reopen: records and anchors written through a
//! file-backed `StoolapRegistry` read back unchanged after the process-level
//! handle is dropped and the database reopened, and the presented ledger
//! verifies against a witness-signed anchor through an inclusion proof after a
//! policy prune.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ed25519_dalek::{Signer, SigningKey};
use octo_algo_ed25519::test_helpers::sample_proof_over;
use octo_algo_ed25519::Ed25519Algorithm;
use octo_ident::test_helpers::{configured_chain_config, test_chain_genesis, test_chain_params};
use octo_ident::{
    append_epoch_record, build_proof, canonical_did_from_key, document_write_context,
    document_write_purpose, epoch_record_signature_preimage, genesis_previous, record_link,
    register_proof_purpose, retention_merkle_root, verify_consistency_proof,
    verify_retention_anchor, AnchorWitness, BindingRegime, ChainConfigStore, ChainId, DidDocument,
    DidRegistry, DidRegistryError, DocumentWriteAuthorization, EpochRetentionPolicyId,
    EpochRetentionRecord, RetentionAnchor, RetentionAnchorStore, RetentionAnchorSurface,
    RetentionLedger, RetentionRecordError, SignedEpochRecord,
};
use octo_ident_storage::StoolapDidRegistry;
use tempfile::TempDir;

/// Tests serialize because stoolap `memory://` shares global catalog state.
static MIGRATION_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    MIGRATION_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn key(seed: u8) -> SigningKey {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = seed.wrapping_add(u8::try_from(i).unwrap_or(0));
    }
    SigningKey::from_bytes(&bytes)
}

fn pubkey(key: &SigningKey) -> [u8; 32] {
    key.verifying_key().to_bytes()
}

fn did_of(public_key: &[u8; 32]) -> String {
    canonical_did_from_key(public_key).as_str().to_owned()
}

fn key_sign(key: &SigningKey, preimage: &[u8]) -> Vec<u8> {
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
    let signature = key_sign(key, &epoch_record_signature_preimage(&record));
    SignedEpochRecord { record, signature }
}

fn signed_with_record(record: EpochRetentionRecord, key: &SigningKey) -> SignedEpochRecord {
    let signature = key_sign(key, &epoch_record_signature_preimage(&record));
    SignedEpochRecord { record, signature }
}

fn write_auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
    octo_algo_ed25519::install().expect("ed25519 install");
    register_proof_purpose(document_write_purpose());
    DocumentWriteAuthorization {
        proof: sample_proof_over(
            seed,
            &document_write_purpose(),
            &document_write_context(doc),
        ),
    }
}

fn chain_with_authority(chain: ChainId, authority_did: String) -> Arc<ChainConfigStore> {
    let params = test_chain_params(
        BindingRegime::ChainFixed,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        BTreeMap::new(),
    );
    let mut genesis = test_chain_genesis(chain, params);
    genesis.amendment_authority.authority_did = authority_did;
    configured_chain_config(genesis)
}

struct Witness {
    did: String,
    key: SigningKey,
}

impl AnchorWitness for Witness {
    fn witness_did(&self) -> &str {
        &self.did
    }

    fn sign_anchor(&self, preimage: &[u8]) -> Vec<u8> {
        key_sign(&self.key, preimage)
    }
}

fn register_fixture_identity(reg: &StoolapDidRegistry, chain: &ChainId, seed: u8) {
    let pk = pubkey(&key(seed));
    let doc = DidDocument {
        public_key: pk,
        revoked: false,
        ..Default::default()
    };
    reg.register_in_chain(chain, &pk, doc.clone(), Some(&write_auth(seed, &doc)))
        .expect("register fixture identity");
}

struct Fixture {
    _dir: TempDir,
    path: String,
    chain: ChainId,
    config: Arc<ChainConfigStore>,
    identity: String,
    hash: [u8; 32],
    anchor: RetentionAnchor,
    full: Vec<EpochRetentionRecord>,
}

fn setup_fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir
        .path()
        .join("retention-ledger.db")
        .to_str()
        .expect("utf8 path")
        .to_owned();
    let chain = ChainId::default();
    let witness_did = did_of(&pubkey(&key(7)));
    let config = chain_with_authority(chain.clone(), witness_did.clone());
    let root = key(1);
    let root_pk = pubkey(&root);
    let identity = did_of(&root_pk);
    let hash = octo_ident::registry::canonical_hash_for_key(&root_pk);
    let alg = Ed25519Algorithm;

    let reg = StoolapDidRegistry::open_path(&path)
        .expect("open")
        .with_chain_config(Arc::clone(&config))
        .with_ledger();
    register_fixture_identity(&reg, &chain, 7);
    register_fixture_identity(&reg, &chain, 1);

    let mut records: Vec<EpochRetentionRecord> = Vec::new();
    for epoch in [2u64, 9, 20] {
        let signed = signed_at(
            &records,
            &identity,
            epoch,
            &root,
            format!("fact-{epoch}").as_bytes(),
        );
        reg.append_signed_record(&hash, &signed, &root_pk, &alg)
            .expect("append");
        records.push(signed.record);
    }
    assert_eq!(records[0].previous, genesis_previous(&identity));
    assert_eq!(records[1].previous, record_link(&records[0]));
    assert_eq!(records[2].previous, record_link(&records[1]));

    // A refused append persists nothing.
    let forged = {
        let record = append_epoch_record(&records, &identity, 30, b"forged".to_vec()).unwrap();
        signed_with_record(record, &key(2))
    };
    assert_eq!(
        reg.append_signed_record(&hash, &forged, &root_pk, &alg),
        Err(DidRegistryError::RetentionLedger(
            RetentionRecordError::SignatureInvalid { epoch: 30 }
        ))
    );
    let duplicate = signed_at(&[], &identity, 9, &root, b"rewrite-9");
    assert_eq!(
        reg.append_signed_record(&hash, &duplicate, &root_pk, &alg),
        Err(DidRegistryError::RetentionLedger(
            RetentionRecordError::DuplicateEpoch { epoch: 9 }
        ))
    );

    let witness = Witness {
        did: witness_did,
        key: key(7),
    };
    let anchor = reg
        .publish_retention_anchor(&chain, &hash, &witness, 20, &alg)
        .expect("publish anchor");
    assert_eq!(anchor.head_epoch, 20);
    assert_eq!(anchor.record_count, 3);
    assert_eq!(
        anchor.root,
        retention_merkle_root(&records, &identity).unwrap()
    );
    verify_retention_anchor(&anchor, &pubkey(&key(7)), &alg).unwrap();

    reg.prune_before(&hash, 9).expect("prune oldest");
    Fixture {
        _dir: dir,
        path,
        chain,
        config,
        identity,
        hash,
        anchor,
        full: records,
    }
}

#[test]
fn ledger_and_anchor_persist_across_restart() {
    let _guard = lock();
    let fx = setup_fixture();
    let alg = Ed25519Algorithm;
    let witness = Witness {
        did: did_of(&pubkey(&key(7))),
        key: key(7),
    };

    let reopened = StoolapDidRegistry::open_path(&fx.path)
        .expect("reopen")
        .with_chain_config(Arc::clone(&fx.config))
        .with_ledger();
    let presented = reopened.signed_records(&fx.hash).expect("presented");
    assert_eq!(presented.len(), 2);
    assert_eq!(presented[0].record.epoch, 9);
    assert_eq!(presented[1].record.epoch, 20);
    let full: Vec<EpochRetentionRecord> = reopened
        .full_prefix_records(&fx.hash)
        .expect("full prefix")
        .into_iter()
        .map(|signed| signed.record)
        .collect();
    assert_eq!(full.len(), 3);
    for record in &full {
        let proof = build_proof(&full, &fx.identity, record.epoch).expect("proof");
        verify_consistency_proof(record, &proof).unwrap();
    }
    let latest = reopened
        .latest_anchor(&fx.hash)
        .expect("latest anchor")
        .expect("anchor persisted");
    assert_eq!(latest.anchor.root, fx.anchor.root);
    assert_eq!(latest.anchor.head_record_hash, fx.anchor.head_record_hash);
    assert_eq!(latest.published_at_epoch, 20);

    // Pruning never changes the anchor's five signed fields: republishing
    // after a prune reproduces them at a new publication epoch.
    let republished = reopened
        .publish_retention_anchor(&fx.chain, &fx.hash, &witness, 21, &alg)
        .expect("republish after prune");
    assert_eq!(republished.root, fx.anchor.root);
    assert_eq!(republished.record_count, fx.anchor.record_count);
}

#[test]
fn pruned_ledger_verifies_against_anchor_after_restart() {
    let _guard = lock();
    let fx = setup_fixture();
    let alg = Ed25519Algorithm;
    let witness = Witness {
        did: did_of(&pubkey(&key(7))),
        key: key(7),
    };

    let reopened = StoolapDidRegistry::open_path(&fx.path)
        .expect("reopen")
        .with_chain_config(Arc::clone(&fx.config))
        .with_ledger();
    let latest = reopened
        .latest_anchor(&fx.hash)
        .expect("latest anchor")
        .expect("anchor persisted");

    // Refused without the inclusion proof, verified with the proof over the
    // full written prefix.
    assert_eq!(
        reopened.verify_presented_ledger_against_anchor(
            &fx.chain,
            &fx.hash,
            &latest.anchor,
            None,
            &alg,
            &alg,
        ),
        Err(DidRegistryError::RetentionLedger(
            RetentionRecordError::MissingPredecessor { epoch: 9 }
        ))
    );
    let proof = build_proof(&fx.full, &fx.identity, 9).expect("inclusion proof");
    reopened
        .verify_presented_ledger_against_anchor(
            &fx.chain,
            &fx.hash,
            &latest.anchor,
            Some(&proof),
            &alg,
            &alg,
        )
        .expect("pruned ledger verifies against the anchor root");

    // Publication cadence survives the restart: epoch 20 is already taken.
    assert_eq!(
        reopened.publish_retention_anchor(&fx.chain, &fx.hash, &witness, 20, &alg),
        Err(DidRegistryError::RetentionLedger(
            RetentionRecordError::AnchorAlreadyPublishedAtEpoch { epoch: 20 }
        ))
    );
}
