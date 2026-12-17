//! RFC-0985 §C7 test vectors and conformance tests for the retention record,
//! its chain link, inclusion proof and anchor surface.
//!
//! TV-0985-2 pins the one-leaf inclusion proof: empty path, empty
//! `position_bits`, `root == leaf`.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use octo_ident::{
    anchor_signature_preimage, append_epoch_record, build_proof, encode_epoch_retention_record_dcs,
    encode_retention_anchor_dcs, epoch_record_signature_preimage, genesis_previous, record_leaf,
    record_link, retention_merkle_root, verify_consistency_proof, verify_presented_ledger,
    verify_retention_anchor, verify_retention_ledger, verify_signed_epoch_record, AlgorithmId,
    ConsistencyProof, EpochRetentionRecord, RetentionAnchor, RetentionRecordError,
    SignatureAlgorithm, SignatureError, SignedEpochRecord, ZkSupport, RETENTION_ANCHOR_DOMAIN,
    RETENTION_CHAIN_DOMAIN, RETENTION_LEAF_DOMAIN, RETENTION_NODE_DOMAIN,
    RETENTION_RECORD_SIGNATURE_DOMAIN,
};

const IDENTITY: &str = "did:octo:zTV0985RetentionRecord";

struct TestEd25519;

impl SignatureAlgorithm for TestEd25519 {
    fn id(&self) -> AlgorithmId {
        AlgorithmId::derive("tv-0985-test-ed25519")
    }

    fn name(&self) -> &'static str {
        "tv-0985-test-ed25519"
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
                alg: "tv-0985-test-ed25519",
                got: public_key.len(),
                expected: 32,
            });
        }
        if signature.len() != 64 {
            return Err(SignatureError::BadSignatureLength {
                alg: "tv-0985-test-ed25519",
                got: signature.len(),
                expected: 64,
            });
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(public_key);
        let verifying = VerifyingKey::from_bytes(&key)
            .map_err(|_| SignatureError::Invalid("tv-0985-test-ed25519"))?;
        let mut sig = [0u8; 64];
        sig.copy_from_slice(signature);
        verifying
            .verify_strict(message, &Signature::from_bytes(&sig))
            .map_err(|_| SignatureError::Invalid("tv-0985-test-ed25519"))
    }
}

fn key(seed: u8) -> SigningKey {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    SigningKey::from_bytes(&bytes)
}

fn public(key: &SigningKey) -> [u8; 32] {
    key.verifying_key().to_bytes()
}

fn sign_record(record: EpochRetentionRecord, key: &SigningKey) -> SignedEpochRecord {
    let preimage = epoch_record_signature_preimage(&record);
    SignedEpochRecord {
        record,
        signature: key.sign(&preimage).to_bytes().to_vec(),
    }
}

fn ledger(epochs: &[u64], key: &SigningKey) -> Vec<SignedEpochRecord> {
    let mut records: Vec<EpochRetentionRecord> = Vec::new();
    let mut signed = Vec::new();
    for epoch in epochs {
        let record = append_epoch_record(
            &records,
            IDENTITY,
            *epoch,
            format!("body-{epoch}").into_bytes(),
        )
        .expect("append");
        signed.push(sign_record(record.clone(), key));
        records.push(record);
    }
    signed
}

fn records_of(signed: &[SignedEpochRecord]) -> Vec<EpochRetentionRecord> {
    signed.iter().map(|s| s.record.clone()).collect()
}

fn anchor_for(records: &[EpochRetentionRecord], witness: &SigningKey) -> RetentionAnchor {
    let head = records.last().expect("non-empty");
    let mut anchor = RetentionAnchor {
        identity: IDENTITY.to_string(),
        head_epoch: head.epoch,
        head_record_hash: record_link(head),
        record_count: u64::try_from(records.len()).unwrap(),
        root: retention_merkle_root(records, IDENTITY).unwrap(),
        witness_signature: Vec::new(),
    };
    let preimage = anchor_signature_preimage(&anchor);
    anchor.witness_signature = witness.sign(&preimage).to_bytes().to_vec();
    anchor
}

#[test]
fn tv_0985_2_one_record_yields_empty_path_and_root_equals_leaf() {
    let key = key(1);
    let signed = ledger(&[1], &key);
    let records = records_of(&signed);
    let proof = build_proof(&records, IDENTITY, 1).unwrap();
    assert!(proof.path.is_empty());
    assert!(proof.position_bits.is_empty());
    assert_eq!(proof.root, proof.leaf);
    assert_eq!(proof.leaf, record_leaf(&records[0]));
    assert_eq!(proof.node_domain, RETENTION_NODE_DOMAIN);
    verify_consistency_proof(&records[0], &proof).unwrap();
}

#[test]
fn multi_leaf_proof_verifies_for_every_leaf_and_rejects_tampering() {
    let key = key(2);
    let signed = ledger(&[1, 4, 9], &key);
    let records = records_of(&signed);
    let root = retention_merkle_root(&records, IDENTITY).unwrap();

    for record in &records {
        let proof = build_proof(&records, IDENTITY, record.epoch).unwrap();
        assert_eq!(proof.root, root);
        assert_eq!(proof.path.len(), 2);
        assert_eq!(proof.position_bits.len(), 2);
        verify_consistency_proof(record, &proof).unwrap();
    }

    let proof = build_proof(&records, IDENTITY, 4).unwrap();
    verify_consistency_proof(&records[1], &proof).unwrap();

    let mut tampered = proof.clone();
    tampered.leaf[0] ^= 1;
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::ProofLeafMismatch)
    );

    let mut tampered = proof.clone();
    tampered.path[0][0] ^= 1;
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::ProofRootMismatch)
    );

    let mut tampered = proof.clone();
    tampered.root[0] ^= 1;
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::ProofRootMismatch)
    );

    let mut tampered = proof.clone();
    tampered.position_bits[0] = !tampered.position_bits[0];
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::ProofRootMismatch)
    );

    let mut tampered = proof.clone();
    tampered.node_domain = b"cipherocto/retention-node/v2".to_vec();
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::NodeDomainMismatch)
    );

    let mut tampered = proof.clone();
    tampered.position_bits.pop();
    assert_eq!(
        verify_consistency_proof(&records[1], &tampered),
        Err(RetentionRecordError::PositionBitsLengthMismatch {
            path_len: 2,
            bits_len: 1,
        })
    );

    // Changing the handed record's identity changes its recomputed leaf.
    let mut changed = records[1].clone();
    changed.identity = "did:octo:zchanged".to_string();
    assert_eq!(
        verify_consistency_proof(&changed, &proof),
        Err(RetentionRecordError::ProofLeafMismatch)
    );
}

#[test]
fn genesis_link_is_exact_and_non_contiguous_epochs_link_to_greatest_lower() {
    // Domain constants and lengths exactly as RFC-0985 §C7.1.2 pins them.
    assert_eq!(RETENTION_LEAF_DOMAIN, b"cipherocto/retention-leaf/v1");
    assert_eq!(RETENTION_NODE_DOMAIN, b"cipherocto/retention-node/v1");
    assert_eq!(RETENTION_CHAIN_DOMAIN, b"cipherocto/retention-chain/v1");
    assert_eq!(RETENTION_ANCHOR_DOMAIN, b"cipherocto/retention-anchor/v1");
    assert_eq!(RETENTION_LEAF_DOMAIN.len(), 28);
    assert_eq!(RETENTION_NODE_DOMAIN.len(), 28);
    assert_eq!(RETENTION_CHAIN_DOMAIN.len(), 29);
    assert_eq!(RETENTION_ANCHOR_DOMAIN.len(), 30);
    assert_ne!(
        RETENTION_RECORD_SIGNATURE_DOMAIN, RETENTION_CHAIN_DOMAIN,
        "pinned record-signature domain must be distinct from the link domain"
    );
    assert_ne!(
        RETENTION_RECORD_SIGNATURE_DOMAIN, RETENTION_LEAF_DOMAIN,
        "pinned record-signature domain must be distinct from the leaf domain"
    );

    // Genesis constant: BLAKE3(RETENTION_CHAIN_DOMAIN || dcs_string(identity)).
    let mut hasher = blake3::Hasher::new();
    hasher.update(RETENTION_CHAIN_DOMAIN);
    hasher.update(&(IDENTITY.len() as u32).to_be_bytes());
    hasher.update(IDENTITY.as_bytes());
    assert_eq!(genesis_previous(IDENTITY), *hasher.finalize().as_bytes());

    // Non-contiguous epochs: 2 links to genesis, 5 links to 2 (not 4), 9 to 5.
    let signed = ledger(&[2, 5, 9], &key(3));
    let records = records_of(&signed);
    assert_eq!(records[0].previous, genesis_previous(IDENTITY));
    assert_eq!(records[1].previous, record_link(&records[0]));
    assert_eq!(records[2].previous, record_link(&records[1]));
    verify_retention_ledger(&signed, &public(&key(3)), &TestEd25519).unwrap();
}

#[test]
fn rewriting_earlier_record_breaks_next_previous() {
    let key = key(4);
    let signed = ledger(&[1, 2, 3], &key);
    let verifier = public(&key);
    verify_retention_ledger(&signed, &verifier, &TestEd25519).unwrap();

    let mut rewritten = signed.clone();
    rewritten[1].record.body = b"rewritten".to_vec();
    let record = rewritten[1].record.clone();
    rewritten[1] = sign_record(record, &key);
    let err = verify_retention_ledger(&rewritten, &verifier, &TestEd25519).unwrap_err();
    assert!(matches!(
        err,
        RetentionRecordError::PreviousMismatch { epoch: 3, .. }
    ));
}

#[test]
fn signature_is_checked_before_linkage() {
    let key = key(5);
    let verifier = public(&key);

    // Valid linkage, invalid signature: refused.
    let mut signed = ledger(&[1, 2], &key);
    signed[0].signature[0] ^= 1;
    assert_eq!(
        verify_retention_ledger(&signed, &verifier, &TestEd25519),
        Err(RetentionRecordError::SignatureInvalid { epoch: 1 })
    );
    assert_eq!(
        verify_signed_epoch_record(&signed[0], &verifier, &TestEd25519),
        Err(RetentionRecordError::SignatureInvalid { epoch: 1 })
    );

    // Both signature and linkage invalid: the signature failure is reported.
    let mut signed = ledger(&[1], &key);
    signed[0].record.previous = [0xee; 32];
    signed[0].signature[0] ^= 1;
    assert_eq!(
        verify_retention_ledger(&signed, &verifier, &TestEd25519),
        Err(RetentionRecordError::SignatureInvalid { epoch: 1 })
    );
}

#[test]
fn anchor_layout_signature_and_presented_ledger_rules() {
    // Anchor five-field DCS layout is pinned byte-for-byte.
    let anchor = RetentionAnchor {
        identity: "did:octo:zabc".to_string(),
        head_epoch: 9,
        head_record_hash: [0x22; 32],
        record_count: 4,
        root: [0x33; 32],
        witness_signature: vec![0x44],
    };
    let mut expected = Vec::new();
    expected.extend_from_slice(&1u32.to_be_bytes());
    expected.extend_from_slice(&13u32.to_be_bytes());
    expected.extend_from_slice(b"did:octo:zabc");
    expected.extend_from_slice(&2u32.to_be_bytes());
    expected.extend_from_slice(&9u64.to_be_bytes());
    expected.extend_from_slice(&3u32.to_be_bytes());
    expected.extend_from_slice(&32u32.to_be_bytes());
    expected.extend_from_slice(&[0x22; 32]);
    expected.extend_from_slice(&4u32.to_be_bytes());
    expected.extend_from_slice(&4u64.to_be_bytes());
    expected.extend_from_slice(&5u32.to_be_bytes());
    expected.extend_from_slice(&32u32.to_be_bytes());
    expected.extend_from_slice(&[0x33; 32]);
    assert_eq!(encode_retention_anchor_dcs(&anchor), expected);
    assert_eq!(
        anchor_signature_preimage(&anchor),
        [RETENTION_ANCHOR_DOMAIN, expected.as_slice()].concat()
    );

    // Record field layout is pinned too.
    let record = EpochRetentionRecord {
        identity: "did:octo:zabc".to_string(),
        epoch: 7,
        previous: [0x11; 32],
        body: vec![0xaa, 0xbb],
    };
    let mut expected_record = Vec::new();
    expected_record.extend_from_slice(&1u32.to_be_bytes());
    expected_record.extend_from_slice(&13u32.to_be_bytes());
    expected_record.extend_from_slice(b"did:octo:zabc");
    expected_record.extend_from_slice(&2u32.to_be_bytes());
    expected_record.extend_from_slice(&7u64.to_be_bytes());
    expected_record.extend_from_slice(&3u32.to_be_bytes());
    expected_record.extend_from_slice(&32u32.to_be_bytes());
    expected_record.extend_from_slice(&[0x11; 32]);
    expected_record.extend_from_slice(&4u32.to_be_bytes());
    expected_record.extend_from_slice(&2u32.to_be_bytes());
    expected_record.extend_from_slice(&[0xaa, 0xbb]);
    assert_eq!(encode_epoch_retention_record_dcs(&record), expected_record);

    let root_key = key(6);
    let witness_key = key(7);
    let signed = ledger(&[1, 2, 3], &root_key);
    let records = records_of(&signed);
    let anchor = anchor_for(&records, &witness_key);
    let root_public = public(&root_key);
    let witness_public = public(&witness_key);

    // Witness signature verifies; a flipped byte is refused.
    verify_retention_anchor(&anchor, &witness_public, &TestEd25519).unwrap();
    let mut bad_anchor = anchor.clone();
    bad_anchor.witness_signature[0] ^= 1;
    assert_eq!(
        verify_retention_anchor(&bad_anchor, &witness_public, &TestEd25519),
        Err(RetentionRecordError::WitnessSignatureInvalid)
    );

    // Full ledger accepted.
    verify_presented_ledger(
        &anchor,
        &signed,
        None,
        &root_public,
        &TestEd25519,
        &witness_public,
        &TestEd25519,
    )
    .unwrap();

    // Truncation from the newest end changes the head and is refused.
    assert_eq!(
        verify_presented_ledger(
            &anchor,
            &signed[..2],
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::AnchorHeadEpochMismatch {
            anchor_epoch: 3,
            head_epoch: 2,
        })
    );

    // Head hash mismatch is refused.
    let mut wrong_hash = anchor.clone();
    wrong_hash.head_record_hash[0] ^= 1;
    let preimage = anchor_signature_preimage(&wrong_hash);
    wrong_hash.witness_signature = witness_key.sign(&preimage).to_bytes().to_vec();
    assert_eq!(
        verify_presented_ledger(
            &wrong_hash,
            &signed,
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::AnchorHeadHashMismatch)
    );

    // Witness signature is checked before ledger checks: a bad signature on
    // an anchor with a mismatched head still reports the signature failure.
    let mut bad_witness = anchor.clone();
    bad_witness.head_epoch = 99;
    bad_witness.witness_signature[0] ^= 1;
    assert_eq!(
        verify_presented_ledger(
            &bad_witness,
            &signed,
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::WitnessSignatureInvalid)
    );
}

#[test]
fn pruned_presented_ledger_and_record_count_lower_bound() {
    let root_key = key(8);
    let witness_key = key(9);
    let signed = ledger(&[1, 2, 3], &root_key);
    let records = records_of(&signed);
    let anchor = anchor_for(&records, &witness_key);
    let root_public = public(&root_key);
    let witness_public = public(&witness_key);

    // Policy prune removes the oldest record (epoch 1), leaving the head intact.
    let pruned = &signed[1..];
    let proof = build_proof(&records, IDENTITY, 2).unwrap();
    verify_presented_ledger(
        &anchor,
        pruned,
        Some(&proof),
        &root_public,
        &TestEd25519,
        &witness_public,
        &TestEd25519,
    )
    .unwrap();

    // Without an inclusion proof the pruned ledger is refused.
    assert_eq!(
        verify_presented_ledger(
            &anchor,
            pruned,
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::MissingPredecessor { epoch: 2 })
    );

    // An inclusion proof against a different root is refused.
    let mut wrong_root = proof.clone();
    wrong_root.root[0] ^= 1;
    assert!(matches!(
        verify_presented_ledger(
            &anchor,
            pruned,
            Some(&wrong_root),
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::ProofRootMismatch)
            | Err(RetentionRecordError::AnchorRootMismatch)
    ));

    // record_count lower-bound rule: a presented ledger shorter than
    // record_count with no inclusion proof is refused, even when the head
    // matches and the earliest record carries the genesis link.
    let mut short_anchor = RetentionAnchor {
        identity: IDENTITY.to_string(),
        head_epoch: records[0].epoch,
        head_record_hash: record_link(&records[0]),
        record_count: 2,
        root: retention_merkle_root(&records, IDENTITY).unwrap(),
        witness_signature: Vec::new(),
    };
    let preimage = anchor_signature_preimage(&short_anchor);
    short_anchor.witness_signature = witness_key.sign(&preimage).to_bytes().to_vec();
    assert_eq!(
        verify_presented_ledger(
            &short_anchor,
            &signed[..1],
            None,
            &root_public,
            &TestEd25519,
            &witness_public,
            &TestEd25519,
        ),
        Err(RetentionRecordError::LedgerShorterThanRecordCount {
            presented: 1,
            record_count: 2,
        })
    );

    // With an inclusion proof against the anchor root it is accepted.
    let proof = build_proof(&records, IDENTITY, 1).unwrap();
    verify_presented_ledger(
        &short_anchor,
        &signed[..1],
        Some(&proof),
        &root_public,
        &TestEd25519,
        &witness_public,
        &TestEd25519,
    )
    .unwrap();

    // A proof type that omits `position_bits` correspondence is refused.
    let bad_proof = ConsistencyProof {
        position_bits: Vec::new(),
        ..proof
    };
    assert_eq!(
        verify_consistency_proof(&records[0], &bad_proof),
        Err(RetentionRecordError::PositionBitsLengthMismatch {
            path_len: 2,
            bits_len: 0,
        })
    );
}
