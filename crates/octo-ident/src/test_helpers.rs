//! Test helpers for canonical DID minting.
//!
//! Mission 0010-b: every test fixture that needs a canonical DID MUST call
//! `sample_did(seed)` from this module instead of inventing a `did:octo:*`
//! literal. This is enforced by the grep audit in Mission 0010-b
//! (acceptance criterion: zero bare-name `did:octo:` literals).
//!
//! ## Usage
//!
//! ```ignore
//! use octo_ident::test_helpers::sample_did;
//!
//! let did = sample_did(1);
//! assert!(did.starts_with("did:octo:z"));
//! ```

use crate::{CanonicalCodec, DidCodec, WireDid};

/// Generate a canonical W3C DID wire form for tests.
///
/// `seed` controls the input pubkey; two calls with the same seed return
/// byte-equal DIDs (deterministic per RFC-0010 §Determinism Requirements).
#[must_use]
pub fn sample_did(seed: u8) -> String {
    let mut pubkey = [0u8; 32];
    for (i, byte) in pubkey.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    let raw = CanonicalCodec::mint(&pubkey);
    let wire: WireDid = CanonicalCodec::raw_to_wire(&raw).expect("mint to wire");
    wire.as_str().to_owned()
}

/// Generate a canonical W3C DID for tests where the caller wants a typed
/// `WireDid` value rather than a `String`.
#[must_use]
pub fn sample_wire(seed: u8) -> WireDid {
    let s = sample_did(seed);
    WireDid(s)
}

/// The **public key** `sample_did` mints from.
///
/// The two are the same key by construction, so a fixture that holds the
/// key can derive the DID — which is what an artifact's write path now
/// asks for (RFC-0975 Rule G1). A fixture that could only produce the
/// DID would be a fixture that could only assert an identity.
#[must_use]
pub fn sample_public_key(seed: u8) -> [u8; 32] {
    let mut pubkey = [0u8; 32];
    for (i, byte) in pubkey.iter_mut().enumerate() {
        *byte = seed.wrapping_add(i as u8);
    }
    pubkey
}

/// A minimal valid [`ChainParams`](crate::ChainParams) for tests that need a
/// bound genesis but do not exercise a particular regime.
///
/// `mission_bounds.min_retention_policy` is set equal to `retention_policy` so
/// the value always passes `ChainParams::validate`'s strength comparison.
#[must_use]
pub fn test_chain_params(
    regime: crate::BindingRegime,
    retention_policy: crate::EpochRetentionPolicyId,
    retention_scope_policy: std::collections::BTreeMap<
        octo_scope::ScopeId,
        crate::EpochRetentionPolicyId,
    >,
) -> crate::ChainParams {
    crate::ChainParams {
        retention_regime: regime,
        retention_policy,
        retention_scope_policy,
        governance_model: crate::GovernanceModelId::DAO,
        blocks_per_epoch: 10,
        epoch_length_ms: 5_000,
        amendment_delay_epochs: 1,
        mission_bounds: crate::MissionBounds {
            min_retention_policy: retention_policy,
            max_participants: 0,
            max_ttl_epochs: 0,
            permitted_governance_models: vec![crate::GovernanceModelId::DAO],
        },
    }
}

/// A valid [`ChainGenesis`](crate::ChainGenesis) for `chain_id` with `params`
/// and a synthetic amendment authority.
#[must_use]
pub fn test_chain_genesis(
    chain_id: crate::ChainId,
    params: crate::ChainParams,
) -> crate::ChainGenesis {
    crate::ChainGenesis {
        chain_id,
        genesis_epoch: 1,
        params,
        amendment_authority: crate::AmendmentAuthority {
            authority_did: "did:octo:ztest-authority".to_owned(),
            governance_model: crate::GovernanceModelId::DAO,
        },
    }
}

/// A `ChainFixed` / `METHOD_SET_ONLY` genesis for `chain_id`, exercising the
/// regime whose documents carry `retention_selection = None`.
#[must_use]
pub fn chain_fixed_genesis(chain_id: crate::ChainId) -> crate::ChainGenesis {
    test_chain_genesis(
        chain_id,
        test_chain_params(
            crate::BindingRegime::ChainFixed,
            crate::EpochRetentionPolicyId::METHOD_SET_ONLY,
            std::collections::BTreeMap::new(),
        ),
    )
}

/// Bind `genesis` into a fresh shared [`ChainConfigStore`](crate::ChainConfigStore)
/// using the canonical policy registry snapshot.
#[must_use]
pub fn configured_chain_config(
    genesis: crate::ChainGenesis,
) -> std::sync::Arc<crate::ChainConfigStore> {
    let store = std::sync::Arc::new(crate::ChainConfigStore::new());
    let snapshot =
        crate::EpochRetentionPolicySnapshot::of(&crate::EpochRetentionPolicyRegistry::new());
    store
        .bind_genesis(genesis, &snapshot)
        .expect("test genesis params are valid");
    store
}

/// A shared chain-config store with a `ChainFixed` / `METHOD_SET_ONLY` genesis
/// bound for `chain_id`, for existing write suites whose documents carry no
/// retention selection.
#[must_use]
pub fn chain_fixed_chain_config(
    chain_id: crate::ChainId,
) -> std::sync::Arc<crate::ChainConfigStore> {
    configured_chain_config(chain_fixed_genesis(chain_id))
}
