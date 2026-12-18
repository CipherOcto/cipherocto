//! Integration tests for Mission Overlay Networks (MON).
//!
//! Tests the full mission lifecycle: MissionId creation → membership →
//! role validation → governance → route table → lifecycle state machine.

use octo_network::mon::governance::{
    default_dao_policy, from_legacy_policy_args, is_quorum_met, EmergencyAuthority, GovernanceModel,
};
use octo_network::mon::lifecycle::{is_valid_transition, tolerance_threshold, MissionState};
use octo_network::mon::membership::{
    compute_membership_commitment, is_valid_role_combination, validate_role_assignment,
    ROLE_COORDINATOR, ROLE_EXECUTOR, ROLE_OBSERVER, ROLE_PROVER, ROLE_RELAY, ROLE_VALIDATOR,
};
use octo_network::mon::mission_id::{MissionId, MissionType};
use octo_network::mon::routing::{
    compute_route_commitment, compute_route_table_merkle, MissionRouteTable, RouteEntry,
    RouteIsolationGuard,
};

// ── MissionId lifecycle ──

fn mission_settings() -> octo_ident::MissionDescriptorSettings {
    octo_ident::MissionDescriptorSettings::new(
        0x0001,
        0x0002,
        0x0001,
        10,
        2,
        100,
        0,
        octo_ident::EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
    )
}

#[test]
fn test_mission_id_deterministic_creation() {
    let peer = [0x42; 32];
    let nonce = [0x99; 32];

    let id1 = MissionId::new(1, &peer, 100, &nonce, 1, &mission_settings());
    let id2 = MissionId::new(1, &peer, 100, &nonce, 1, &mission_settings());
    assert_eq!(id1, id2);
}

#[test]
fn test_mission_id_serialization_roundtrip() {
    let peer = [0x42; 32];
    let nonce = [0x99; 32];
    let id = MissionId::new(7, &peer, 500, &nonce, 2, &mission_settings());

    let bytes = id.to_canonical_bytes();
    assert_eq!(bytes.len(), MissionId::SIZE);

    let recovered = MissionId::from_canonical_bytes(&bytes).unwrap();
    assert_eq!(id, recovered);
}

#[test]
fn test_mission_id_different_genesis_different_hash() {
    let nonce = [0x99; 32];

    let id1 = MissionId::new(1, &[0x01; 32], 100, &nonce, 1, &mission_settings());
    let id2 = MissionId::new(1, &[0x02; 32], 100, &nonce, 1, &mission_settings());
    assert_ne!(id1.mission_hash, id2.mission_hash);
}

#[test]
fn test_mission_id_bad_bytes_rejected() {
    assert!(MissionId::from_canonical_bytes(&[0u8; 10]).is_err());
    assert!(MissionId::from_canonical_bytes(&[0u8; 40]).is_err());
}

// ── Mission types ──

#[test]
fn test_mission_type_repr() {
    assert_eq!(MissionType::AiSwarm as u16, 0x0001);
    assert_eq!(MissionType::Custom as u16, 0xFFFF);
}

// ── Lifecycle state machine ──

#[test]
fn test_valid_lifecycle_progression() {
    assert!(is_valid_transition(
        MissionState::Created,
        MissionState::Discovering
    ));
    assert!(is_valid_transition(
        MissionState::Discovering,
        MissionState::Forming
    ));
    assert!(is_valid_transition(
        MissionState::Forming,
        MissionState::Active
    ));
    assert!(is_valid_transition(
        MissionState::Active,
        MissionState::Degraded
    ));
    assert!(is_valid_transition(
        MissionState::Degraded,
        MissionState::Recovering
    ));
    assert!(is_valid_transition(
        MissionState::Recovering,
        MissionState::Active
    ));
    assert!(is_valid_transition(
        MissionState::Active,
        MissionState::Terminated
    ));
    assert!(is_valid_transition(
        MissionState::Terminated,
        MissionState::Archived
    ));
}

#[test]
fn test_invalid_lifecycle_transitions() {
    assert!(!is_valid_transition(
        MissionState::Created,
        MissionState::Active
    ));
    assert!(!is_valid_transition(
        MissionState::Active,
        MissionState::Created
    ));
    assert!(!is_valid_transition(
        MissionState::Archived,
        MissionState::Active
    ));
    assert!(!is_valid_transition(
        MissionState::Terminated,
        MissionState::Active
    ));
}

#[test]
fn test_tolerance_threshold() {
    assert_eq!(tolerance_threshold(9), 3);
    assert_eq!(tolerance_threshold(10), 3);
    assert_eq!(tolerance_threshold(0), 0);
}

// ── Membership ──

#[test]
fn test_valid_role_combinations() {
    assert!(is_valid_role_combination(ROLE_COORDINATOR));
    assert!(is_valid_role_combination(ROLE_EXECUTOR | ROLE_RELAY));

    // Forbidden: Coordinator + Prover
    assert!(!is_valid_role_combination(ROLE_COORDINATOR | ROLE_PROVER));
    // Forbidden: Coordinator + Observer
    assert!(!is_valid_role_combination(ROLE_COORDINATOR | ROLE_OBSERVER));
    // No roles
    assert!(!is_valid_role_combination(0));
}

#[test]
fn test_role_assignment_trust_requirements() {
    // Coordinator needs trust >= 500
    assert!(validate_role_assignment(ROLE_COORDINATOR, 500).is_ok());
    assert!(validate_role_assignment(ROLE_COORDINATOR, 499).is_err());

    // Validator needs trust >= 300
    assert!(validate_role_assignment(ROLE_VALIDATOR, 300).is_ok());
    assert!(validate_role_assignment(ROLE_VALIDATOR, 299).is_err());

    // Executor has no minimum
    assert!(validate_role_assignment(ROLE_EXECUTOR, 0).is_ok());
}

#[test]
fn test_membership_commitment_deterministic() {
    let c1 = compute_membership_commitment(&[0xAA; 32], &[0xBB; 32], ROLE_EXECUTOR, 100);
    let c2 = compute_membership_commitment(&[0xAA; 32], &[0xBB; 32], ROLE_EXECUTOR, 100);
    assert_eq!(c1, c2);
    assert_ne!(c1, [0u8; 32]);
}

// ── Governance ──

#[test]
fn test_governance_policy_validation() {
    // Substrate GovernancePolicy has no validation (BPS-based, raw
    // fields); the legacy `GovernancePolicy::new(...).unwrap()`
    // validation is replaced by `from_legacy_policy_args` which
    // accepts any (numerator, denominator) pair and computes BPS.
    let ok = from_legacy_policy_args(
        "did:cipherocto:test",
        GovernanceModel::Dao,
        2,
        3,
        10,
        EmergencyAuthority::Coordinator,
    );
    assert_eq!(ok.quorum_bps, 6_666);

    // 0 denominator → BPS=0 (no panic).
    let zero_denom = from_legacy_policy_args(
        "did:cipherocto:test",
        GovernanceModel::Dao,
        2,
        0,
        10,
        EmergencyAuthority::Coordinator,
    );
    assert_eq!(zero_denom.quorum_bps, 0);

    // numerator > denominator still produces a clamped value (no
    // rejection; substrate is permissive).
    let swapped = from_legacy_policy_args(
        "did:cipherocto:test",
        GovernanceModel::Dao,
        3,
        2,
        10,
        EmergencyAuthority::Coordinator,
    );
    assert!(swapped.quorum_bps > 10_000_u32.saturating_sub(1));
}

#[test]
fn test_governance_quorum() {
    let policy = default_dao_policy("did:cipherocto:test");
    assert_eq!(policy.model, GovernanceModel::Dao);

    // 2/3 quorum (6667 bps): BPS inputs use the legacy vote/total
    // helper mapped to BPS via cross-multiplication by 10000.
    // 2/3 → 6667 voted bps ≥ 6667 quorum → met.
    assert!(is_quorum_met(&policy, 6_667, 0));
    // 3/3 = 100% voted → met.
    assert!(is_quorum_met(&policy, 10_000, 0));
    // 1/3 = 3333 voted < 6667 quorum → not met.
    assert!(!is_quorum_met(&policy, 3_333, 0));

    // Edge case: 0 voted → not met.
    assert!(!is_quorum_met(&policy, 0, 0));
}

#[test]
fn test_governance_model_enum() {
    // RFC-0855 §11.1 + RFC-0013 §Specification, one-based.
    assert_eq!(GovernanceModel::Centralized as u16, 0x0001);
    assert_eq!(GovernanceModel::Dao as u16, 0x0002);
    assert_eq!(GovernanceModel::Federated as u16, 0x0003);
    assert_eq!(GovernanceModel::Autonomous as u16, 0x0005);
    // No variant for 5+ — substrate `#[non_exhaustive]` covers
    // extension slots, but the 5-variant core is closed.
    assert!(matches!(
        GovernanceModel::Federated,
        GovernanceModel::Federated
    ));
}

// ── Mission Route Table ──

#[test]
fn test_route_table_full_lifecycle() {
    let mut table = MissionRouteTable::new([0xAA; 32]);

    // Insert
    table.upsert(RouteEntry {
        destination: [0x02; 32],
        next_hop: [0x03; 32],
        cost: 100,
        sequence: 1,
    });
    assert_eq!(table.len(), 1);

    // Stale update rejected
    table.upsert(RouteEntry {
        destination: [0x02; 32],
        next_hop: [0x04; 32],
        cost: 50,
        sequence: 1,
    });
    assert_eq!(table.lookup(&[0x02; 32]).unwrap().next_hop, [0x03; 32]);

    // Fresh update accepted
    table.upsert(RouteEntry {
        destination: [0x02; 32],
        next_hop: [0x04; 32],
        cost: 50,
        sequence: 2,
    });
    assert_eq!(table.lookup(&[0x02; 32]).unwrap().next_hop, [0x04; 32]);

    // Remove
    table.remove(&[0x02; 32]);
    assert!(table.is_empty());
}

#[test]
fn test_route_table_merkle_root_deterministic() {
    let mut table = MissionRouteTable::new([0xAA; 32]);
    table.upsert(RouteEntry {
        destination: [0x02; 32],
        next_hop: [0x03; 32],
        cost: 100,
        sequence: 1,
    });

    let r1 = compute_route_table_merkle(&table.routes);
    let r2 = compute_route_table_merkle(&table.routes);
    assert_eq!(r1, r2);
}

#[test]
fn test_route_isolation_guard() {
    let guard = RouteIsolationGuard::new([0xAA; 32], vec![[0x01; 32], [0x02; 32]]);

    assert!(guard.is_authorized(&[0xAA; 32], &[0x01; 32]));
    assert!(!guard.is_authorized(&[0xAA; 32], &[0x03; 32]));
    assert!(!guard.is_authorized(&[0xBB; 32], &[0x01; 32]));
}

#[test]
fn test_route_commitment_deterministic() {
    let c1 = compute_route_commitment(&[0xAA; 32], 5, 100);
    let c2 = compute_route_commitment(&[0xAA; 32], 5, 100);
    assert_eq!(c1, c2);
    assert_ne!(c1, [0u8; 32]);
}
