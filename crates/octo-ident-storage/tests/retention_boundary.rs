//! RFC-0984 / RFC-0985 — the retention-policy seam at the Stoolap storage
//! boundary.
//!
//! Proves, against the persistent `StoolapDidRegistry`:
//!
//! - an unconfigured chain refuses writes (`UnconfiguredChain`) on both
//!   `register` and `register_in_chain`;
//! - `ChainFixed`, `DocumentNamed` and `ScopeMapped` resolve through the
//!   chain's bound `ChainConfigStore` at the write boundary;
//! - `retention_selection` and `retention_high_water` persist round-trip and
//!   legacy rows with NULL retention columns read back as `None` / empty;
//! - a mark returned by `MARK_AND_REPORT` is stored in `did_retention_marks`
//!   beside the row and never alters the signed document body;
//! - the active chain params are re-read on every write, so an amendment that
//!   becomes active between writes changes the regime the next write sees.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use octo_algo_ed25519::test_helpers::{sample_proof_over, sample_public_key};
use octo_ident::test_helpers::{chain_fixed_chain_config, test_chain_genesis, test_chain_params};
use octo_ident::{
    amendment_context, chain_params_amendment_purpose, document_write_context,
    document_write_purpose, register_proof_purpose, AmendmentAuthority, AmendmentAuthorization,
    BindingRegime, ChainConfigError, ChainConfigStore, ChainGenesis, ChainId, DidDocument,
    DidRegistry, DidRegistryError, DocumentWriteAuthorization, EpochRetentionPolicyId,
    EpochRetentionPolicyRegistry, EpochRetentionPolicySnapshot, GovernanceModelId, ParamsAmendment,
    PayloadKind, ProposalPayload, ProposalRecord, ProposalSource, RetentionGap, RetentionHighWater,
    RetentionMark, RetentionMarkRecord, RetentionSelection, RetentionSelectionError,
};
use octo_ident_storage::StoolapDidRegistry;
use octo_scope::{ScopeId, ScopeKind};

/// Tests serialize because stoolap `memory://` shares global catalog state.
static MIGRATION_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    MIGRATION_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn sample_pk(seed: u8) -> [u8; 32] {
    sample_public_key(seed)
}

fn sample_hash(seed: u8) -> [u8; 32] {
    use octo_ident::{CanonicalCodec, DidCodec};
    CanonicalCodec::mint(&sample_pk(seed)).hash
}

fn auth(seed: u8, doc: &DidDocument) -> DocumentWriteAuthorization {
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

fn doc_for(seed: u8) -> DidDocument {
    DidDocument {
        public_key: sample_pk(seed),
        revoked: false,
        ..Default::default()
    }
}

fn selection_doc(seed: u8, selection: Option<RetentionSelection>) -> DidDocument {
    DidDocument {
        public_key: sample_pk(seed),
        revoked: false,
        retention_selection: selection,
        ..Default::default()
    }
}

fn write(reg: &StoolapDidRegistry, seed: u8, doc: DidDocument) -> Result<(), DidRegistryError> {
    let a = auth(seed, &doc);
    reg.register(&sample_pk(seed), doc, Some(&a))
}

fn params_with(
    regime: BindingRegime,
    policy: EpochRetentionPolicyId,
    scope_map: BTreeMap<ScopeId, EpochRetentionPolicyId>,
) -> octo_ident::ChainParams {
    test_chain_params(regime, policy, scope_map)
}

/// A chain-config store with `params` bound as genesis for the default chain.
fn config_with(params: octo_ident::ChainParams) -> Arc<ChainConfigStore> {
    let store = Arc::new(ChainConfigStore::new());
    let snapshot = EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new());
    store
        .bind_genesis(test_chain_genesis(ChainId::default(), params), &snapshot)
        .expect("test genesis binds");
    store
}

fn registry_with(params: octo_ident::ChainParams) -> StoolapDidRegistry {
    StoolapDidRegistry::open_in_memory()
        .expect("open")
        .with_chain_config(config_with(params))
}

fn scope(seed: u8) -> ScopeId {
    ScopeId::new(ScopeKind::IDENTITY, [seed; 32])
}

fn high_water(purpose: &str, epoch: u64) -> RetentionHighWater {
    RetentionHighWater {
        purpose: purpose.to_owned(),
        high_epoch: epoch,
    }
}

#[test]
fn unconfigured_chain_refuses_register_and_register_in_chain() {
    let _guard = lock();
    let reg = StoolapDidRegistry::open_in_memory().expect("open");
    let doc = doc_for(0x10);
    let err = write(&reg, 0x10, doc.clone()).expect_err("unconfigured chain must refuse");
    assert_eq!(
        err,
        DidRegistryError::ChainConfig(ChainConfigError::UnconfiguredChain {
            chain: ChainId::default()
        })
    );
    assert!(reg.resolve(&sample_hash(0x10)).expect("resolve").is_none());

    let chain = ChainId::default();
    let a = auth(0x10, &doc);
    let err = reg
        .register_in_chain(&chain, &sample_pk(0x10), doc, Some(&a))
        .expect_err("unconfigured chain must refuse on register_in_chain");
    assert!(matches!(
        err,
        DidRegistryError::ChainConfig(ChainConfigError::UnconfiguredChain { .. })
    ));
    assert!(reg
        .resolve_in_chain(&chain, &sample_hash(0x10))
        .expect("resolve")
        .is_none());
}

#[test]
fn chain_fixed_admits_none_selection_and_refuses_any_selection() {
    let _guard = lock();
    let reg = registry_with(params_with(
        BindingRegime::ChainFixed,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        BTreeMap::new(),
    ));
    let doc = doc_for(0x11);
    write(&reg, 0x11, doc.clone()).expect("ChainFixed admits a None selection");
    assert_eq!(reg.resolve(&sample_hash(0x11)).expect("resolve"), Some(doc));

    for sel in [
        RetentionSelection::Policy(EpochRetentionPolicyId::METHOD_SET_ONLY),
        RetentionSelection::Scope(scope(1)),
    ] {
        let err = write(&reg, 0x12, selection_doc(0x12, Some(sel)))
            .expect_err("ChainFixed must refuse a document selection");
        assert_eq!(
            err,
            DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
        );
    }
}

#[test]
fn document_named_selection_and_high_water_persist_round_trip() {
    let _guard = lock();
    let reg = registry_with(params_with(
        BindingRegime::DocumentNamed,
        EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        BTreeMap::new(),
    ));
    let mut doc = selection_doc(
        0x20,
        Some(RetentionSelection::Policy(
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        )),
    );
    doc.retention_high_water = vec![high_water("envelope-sign", 5)];
    write(&reg, 0x20, doc.clone()).expect("write at floor");
    let resolved = reg
        .resolve(&sample_hash(0x20))
        .expect("resolve")
        .expect("present");
    assert_eq!(resolved.retention_selection, doc.retention_selection);
    assert_eq!(resolved.retention_high_water, doc.retention_high_water);

    // A fresh handle over the same database reads the same persisted fields.
    let db = reg.database().clone();
    let second = StoolapDidRegistry::from_database(db)
        .with_chain_config(Arc::clone(reg.retention_boundary().chain_config()));
    let again = second
        .resolve(&sample_hash(0x20))
        .expect("resolve")
        .expect("present");
    assert_eq!(again.retention_selection, doc.retention_selection);
    assert_eq!(again.retention_high_water, doc.retention_high_water);
}

#[test]
fn document_named_refuses_below_floor_and_downgrade() {
    let _guard = lock();
    let reg = registry_with(params_with(
        BindingRegime::DocumentNamed,
        EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        BTreeMap::new(),
    ));
    let weak = EpochRetentionPolicyId::METHOD_SET_ONLY;
    let err = write(
        &reg,
        0x21,
        selection_doc(0x21, Some(RetentionSelection::Policy(weak))),
    )
    .expect_err("below-floor first write must refuse");
    assert_eq!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::BelowChainFloor {
            policy: weak,
            floor: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            policy_strength: octo_ident::RetentionStrength::Unretained,
            floor_strength: octo_ident::RetentionStrength::Marked,
        })
    );

    let strong = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
    write(
        &reg,
        0x22,
        selection_doc(0x22, Some(RetentionSelection::Policy(strong))),
    )
    .expect("at-floor first write");
    let err = write(
        &reg,
        0x22,
        selection_doc(0x22, Some(RetentionSelection::Policy(weak))),
    )
    .expect_err("downgrade must refuse");
    assert!(matches!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::BelowChainFloor { .. })
    ));
}

#[test]
fn document_named_refuses_unknown_policy_selection() {
    let _guard = lock();
    let reg = registry_with(params_with(
        BindingRegime::DocumentNamed,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        BTreeMap::new(),
    ));
    let unknown = EpochRetentionPolicyId(0x0010);
    let err = write(
        &reg,
        0x23,
        selection_doc(0x23, Some(RetentionSelection::Policy(unknown))),
    )
    .expect_err("unknown policy must refuse");
    assert_eq!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::UnknownPolicy {
            id: unknown
        })
    );
}

#[test]
fn scope_mapped_selection_persists_and_unmapped_scope_refuses() {
    let _guard = lock();
    let mut map = BTreeMap::new();
    map.insert(scope(1), EpochRetentionPolicyId::METHOD_SET_ONLY);
    let reg = registry_with(params_with(
        BindingRegime::ScopeMapped,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        map,
    ));

    // Wrong selection shape is refused.
    let err = write(
        &reg,
        0x30,
        selection_doc(
            0x30,
            Some(RetentionSelection::Policy(
                EpochRetentionPolicyId::METHOD_SET_ONLY,
            )),
        ),
    )
    .expect_err("ScopeMapped requires a Scope selection");
    assert_eq!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
    );

    // Mapped scope lands and round-trips.
    let doc = selection_doc(0x31, Some(RetentionSelection::Scope(scope(1))));
    write(&reg, 0x31, doc.clone()).expect("mapped scope write");
    let resolved = reg
        .resolve(&sample_hash(0x31))
        .expect("resolve")
        .expect("present");
    assert_eq!(resolved.retention_selection, doc.retention_selection);

    // Unmapped scope refuses with ScopeNotMapped.
    let err = write(
        &reg,
        0x32,
        selection_doc(0x32, Some(RetentionSelection::Scope(scope(2)))),
    )
    .expect_err("unmapped scope must refuse");
    assert_eq!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::ScopeNotMapped {
            scope: scope(2)
        })
    );
}

#[test]
fn legacy_null_retention_columns_read_as_absent() {
    let _guard = lock();
    let reg = StoolapDidRegistry::open_in_memory().expect("open");
    let seed = 0x40;
    let pk = sample_pk(seed);
    let hash = sample_hash(seed);
    let chain_bytes = ChainId::default()
        .namespace()
        .expect("namespace")
        .canonical_bytes()
        .to_vec();
    reg.database()
        .execute(
            "INSERT INTO did_registry \
             (canonical_hash, public_key, revoked, updated_at_unix_ms, chain_id, \
              retention_selection, retention_high_water) \
             VALUES (?, ?, 0, ?, ?, NULL, NULL)",
            (hash.to_vec(), pk.to_vec(), 1_i64, chain_bytes),
        )
        .expect("legacy row inserts");
    let resolved = reg
        .resolve(&hash)
        .expect("resolve legacy row")
        .expect("present");
    assert_eq!(resolved.public_key, pk);
    assert_eq!(resolved.retention_selection, None);
    assert!(resolved.retention_high_water.is_empty());
}

#[test]
fn mark_and_report_persists_mark_beside_row_without_altering_document() {
    let _guard = lock();
    let reg = registry_with(params_with(
        BindingRegime::ChainFixed,
        EpochRetentionPolicyId::MARK_AND_REPORT,
        BTreeMap::new(),
    ));
    let seed = 0x50;
    let mut stored = doc_for(seed);
    stored.retention_high_water = vec![high_water("envelope-sign", 5)];
    write(&reg, seed, stored).expect("first write");
    assert!(reg
        .retention_marks(&ChainId::default(), &sample_hash(seed))
        .expect("marks query")
        .is_empty());

    let incoming = doc_for(seed);
    write(&reg, seed, incoming.clone()).expect("write lands with a mark");

    // The document body is exactly the incoming document — no mark injected.
    assert_eq!(
        reg.resolve(&sample_hash(seed)).expect("resolve"),
        Some(incoming)
    );
    let marks = reg
        .retention_marks(&ChainId::default(), &sample_hash(seed))
        .expect("marks query");
    assert_eq!(
        marks,
        vec![RetentionMarkRecord {
            identity: octo_ident::did_forms::canonical_did_from_key(&sample_pk(seed))
                .as_str()
                .to_owned(),
            mark: RetentionMark {
                epoch: 5,
                gap: RetentionGap::RecordLoss,
            },
        }]
    );

    // The mark survives a fresh boundary read through the same database.
    let db = reg.database().clone();
    let second = StoolapDidRegistry::from_database(db);
    assert_eq!(
        second
            .retention_marks(&ChainId::default(), &sample_hash(seed))
            .expect("marks query"),
        marks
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

/// `ChainEpochSource` numbers the first epoch 1, so height `e - 1` reads
/// epoch `e`.
fn epoch_clock(
    height: Arc<std::sync::atomic::AtomicU64>,
) -> Arc<dyn octo_time::clock::EpochSource> {
    use std::sync::atomic::Ordering;
    Arc::new(
        octo_time::epoch::ChainEpochSource::new(
            Arc::new(move || Some(height.load(Ordering::SeqCst))),
            1,
            3_600_000,
            0,
            1,
        )
        .expect("epoch source admissible"),
    )
}

#[test]
fn active_chain_params_are_reread_per_write() {
    use std::sync::atomic::{AtomicU64, Ordering};

    let _guard = lock();
    let chain = ChainId::default();
    let authority_seed = 7u8;
    let authority_pk = sample_pk(authority_seed);
    let authority_did = octo_ident::did_forms::canonical_did_from_key(&authority_pk)
        .as_str()
        .to_owned();

    let genesis_params = params_with(
        BindingRegime::ChainFixed,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        BTreeMap::new(),
    );
    let genesis = ChainGenesis {
        chain_id: chain.clone(),
        genesis_epoch: 1,
        params: genesis_params,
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

    let height = Arc::new(AtomicU64::new(0)); // epoch 1
    let reg = StoolapDidRegistry::open_in_memory()
        .expect("open")
        .with_chain_config(config.clone())
        .with_epoch_source(epoch_clock(height.clone()));

    // Epoch 1: ChainFixed admits a None selection.
    write(&reg, 0x60, doc_for(0x60)).expect("epoch 1 ChainFixed write");

    // Propose a replacement DocumentNamed regime applying at epoch 2.
    let replacement = params_with(
        BindingRegime::DocumentNamed,
        EpochRetentionPolicyId::METHOD_SET_ONLY,
        BTreeMap::new(),
    );
    let proposal_id = [0x31u8; 32];
    let payload = ProposalPayload {
        kind: PayloadKind::CHAIN_PARAMS,
        body: vec![0x01],
    };
    let proof = sample_proof_over(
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

    // Still epoch 1: the pending amendment does not affect this write.
    write(&reg, 0x61, doc_for(0x61)).expect("pending amendment not yet active");

    // Epoch 2: the next write re-reads the active params and sees
    // DocumentNamed, so a None selection is refused.
    height.store(1, Ordering::SeqCst);
    let err = write(&reg, 0x62, doc_for(0x62))
        .expect_err("DocumentNamed requires a selection after the boundary");
    assert_eq!(
        err,
        DidRegistryError::RetentionSelection(RetentionSelectionError::InvalidSelection)
    );

    // A conforming DocumentNamed selection lands at epoch 2.
    write(
        &reg,
        0x63,
        selection_doc(
            0x63,
            Some(RetentionSelection::Policy(
                EpochRetentionPolicyId::METHOD_SET_ONLY,
            )),
        ),
    )
    .expect("DocumentNamed write after boundary");
}

#[test]
fn chain_fixed_chain_config_helper_binds_default_chain() {
    let _guard = lock();
    let reg = StoolapDidRegistry::open_in_memory()
        .expect("open")
        .with_chain_config(chain_fixed_chain_config(ChainId::default()));
    write(&reg, 0x70, doc_for(0x70)).expect("chain_fixed helper admits default chain");
    assert!(reg.resolve(&sample_hash(0x70)).expect("resolve").is_some());
}
