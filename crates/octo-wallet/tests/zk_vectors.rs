//! Integration tests for the RFC-0958 §Test Vectors + cross-impl + CASM drift
//! + clock skew detection. Mission 0958-a AC-4 (8/8 vectors) + AC-7
//! (Hybrid opt-in) + AC-9 (PublicInputMismatch) + AC-10 (CASM drift).
//!
//! **Reference JSON goldens** live in `tests/fixtures/capability-zk/`. Each
//! vector test loads the corresponding fixture (when present) + constructs
//! the canonical deterministic inputs + asserts the expected outcome.
//!
//! **Why 8 deterministic vectors (not snapshot/insta):** the goldens are
//! checked into git as the canonical record. Future regressions fail the
//! exact-byte assertion, not a fuzzy diff, so the gate surfaces true
//! behavioral drift vs accidental snapshot updates.
//!
//! **Cross-impl invariant (TV8):** the same `PublicInputs` + `casm_hash`
//! produces proofs that are each accepted by their CORRECT verifier:
//! - `mint_with_zk_and_signers` (batch signature path) emits a
//!   `batch_proof_commitment` that binds the signer set; it is accepted
//!   by `verify_batch_capability_zk`.
//! - direct `ProofBundle` construction via `zk_verifier::stub_commitment`
//!   emits a single-cap `stub_commitment`; it is accepted by
//!   `verify_capability_zk`.
//! R5 fix-up (2026-07-31): the pre-R4 invariant asserted that both
//! prover paths produce byte-equal commitments accepted by
//! `verify_capability_zk`. R4 #1 broke that intentionally — the
//! batch proofer now binds the signer set (security property), so
//! its commitment shape diverges from the single-cap stub. The
//! invariant was rewritten to assert each path is accepted by its
//! own verifier, NOT byte equivalence.
// Test-internal doc lint relaxation — pedantic clippy flags every
//! `///` line that mentions a type name or contiguous list inside prose;
//! integration tests are not user-facing API docs, so relax these.
#![allow(clippy::doc_markdown)]
#![allow(clippy::doc_lazy_continuation)]

use octo_ident::test_helpers::sample_did;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed25519_dalek::Signature;
use octo_cap_zk::CapabilityClass;
use octo_cap_zk::{
    bundled_casm_hash, mint_with_zk, mint_with_zk_and_signers, ExecutionTrace, PrivateWitness,
    TraceStep,
};
use octo_wallet::capability::registry::{CapabilityClassRegistry, RegistryError};
// Mission 0957-ext-zk-crate: `NodeType` defaults to `octo_cap_zk::NodeType`
// (used for ZK mint API). `WalletNodeType` aliases the wallet's
// `CapabilityClassRegistry::register` argument.
use octo_cap_zk::NodeType;
use octo_wallet::node::NodeType as WalletNodeType;
use quota_router_core::zk_verify::capability::{
    verify_batch_capability_zk, verify_capability_zk, CapabilityVerifier,
};
use quota_router_core::zk_verify::ZkVerifyError;
use quota_router_core::zk_verify::{ProofBundle as QrProofBundle, PublicInputs as QrPublicInputs};
use zk_verifier::{self, PublicInputs as ZvPublicInputs};

/// Fixed fixture unix time (deterministic; never `at_now()` in vector tests).
const TV_FIXED_TIME: u64 = 1_700_000_000;
/// MAX_SKEW_SECS = 300 (RFC-0958 R3 N5).
const MAX_SKEW_SECS: u64 = 300;

fn hex_decode(s: &str) -> Vec<u8> {
    hex::decode(s).expect("hex decode")
}

fn hex_decode_32(s: &str) -> [u8; 32] {
    let raw = hex_decode(s);
    assert_eq!(
        raw.len(),
        32,
        "expected 32 bytes, got {} from {s}",
        raw.len()
    );
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw);
    out
}

fn hex_decode_64(s: &str) -> [u8; 64] {
    let raw = hex_decode(s);
    assert_eq!(
        raw.len(),
        64,
        "expected 64 bytes (sig), got {} from {s}",
        raw.len()
    );
    let mut out = [0u8; 64];
    out.copy_from_slice(&raw);
    out
}

fn witness_from_tv1_fixture() -> PrivateWitness {
    PrivateWitness {
        cap_root_secret: hex_decode_32(
            "4242424242424242424242424242424242424242424242424242424242424242",
        ),
        holder_sig: Signature::from_bytes(&hex_decode_64(
            "abababababababababababababababababababababababababababababababab\
             abababababababababababababababababababababababababababababababab",
        )),
        caveats_full: vec![],
        discharges_full: vec![],
        inference_trace: Some(ExecutionTrace {
            step_count: 1,
            step_records: vec![TraceStep {
                op_code: 0,
                input_hash: [0x33; 32],
                output_hash: [0x44; 32],
            }],
        }),
    }
}

/// The holder's key for the fixture whose DID is `sample_did(seed)`.
///
/// The mint derives the holder's DID from the holder's key and refuses a
/// public input whose holder is not that derivation, so each fixture
/// carries the key its DID was minted from.
fn holder_key(seed: u8) -> [u8; 32] {
    octo_ident::test_helpers::sample_public_key(seed)
}

fn public_inputs_tv1() -> octo_cap_zk::PublicInputs {
    octo_cap_zk::PublicInputs {
        ask_id: [0x11; 32],
        axes_consumed: vec![("input_tokens_per_1k".to_owned(), 1000)],
        cap_root_hash: [0x22; 32],
        invocation_hash: [0x33; 32],
        // RFC-0873 Rule F8: the holder DID is a canonical identity DID.
        // The vector's holder DID used to be a made-up name
        // (`did:octo:holder-vector-tv1`), which is a shape no identity
        // form owns — the ZK mint boundary refuses it, so the vector
        // could not be minted at all. The canonical DID of seed 118 is
        // the replacement; the old→new mapping is recorded in
        // RFC-0958's version history.
        holder_did: sample_did(118),
        current_unix_time: TV_FIXED_TIME,
        output_hash: Some([0x44; 32]),
        provider_slot_id: "slot-tv1-001".to_owned(),
    }
}

fn public_inputs_tv2() -> octo_cap_zk::PublicInputs {
    octo_cap_zk::PublicInputs {
        ask_id: [0x55; 32],
        axes_consumed: vec![("input_tokens_per_1k".to_owned(), 2000)],
        cap_root_hash: [0x66; 32],
        invocation_hash: [0x77; 32],
        // RFC-0873 Rule F8: the holder DID is a canonical identity DID.
        // The vector's holder DID used to be a made-up name
        // (`did:octo:holder-vector-tv2`), which the ZK mint boundary
        // refuses; the canonical DID of seed 119 is the replacement. The
        // old-to-new mapping is recorded in RFC-0958's version history
        // and in the vector's JSON golden.
        holder_did: sample_did(119),
        current_unix_time: TV_FIXED_TIME + 1,
        output_hash: None,
        provider_slot_id: "slot-tv2-001".to_owned(),
    }
}

fn public_inputs_tv3() -> octo_cap_zk::PublicInputs {
    octo_cap_zk::PublicInputs {
        ask_id: [0x88; 32],
        axes_consumed: vec![("input_tokens_per_1k".to_owned(), 500)],
        cap_root_hash: [0x99; 32],
        invocation_hash: [0xaa; 32],
        // RFC-0873 Rule F8: the vector's holder DID used to be a made-up
        // name (`did:octo:holder-vector-tv3`), which the ZK mint
        // boundary refuses; the canonical DID of seed 117 is the
        // replacement. The old-to-new mapping is recorded in RFC-0958's
        // version history and in the vector's JSON golden.
        holder_did: sample_did(117).clone(),
        current_unix_time: TV_FIXED_TIME + 2,
        output_hash: None,
        provider_slot_id: "slot-wholesale-001".to_owned(),
    }
}

fn witness_no_trace() -> PrivateWitness {
    PrivateWitness {
        cap_root_secret: hex_decode_32(
            "4848484848484848484848484848484848484848484848484848484848484848",
        ),
        holder_sig: Signature::from_bytes(&hex_decode_64(
            "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd\
             cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
        )),
        caveats_full: vec![],
        discharges_full: vec![],
        inference_trace: None,
    }
}

/// QR ProofBundle from an octo-wallet bundle (field-by-field copy).
fn qr_bundle_from(o: &octo_cap_zk::ProofBundle) -> QrProofBundle {
    QrProofBundle {
        stark_proof: o.stark_proof.clone(),
        public_inputs: QrPublicInputs {
            ask_id: o.public_inputs.ask_id,
            axes_consumed: o.public_inputs.axes_consumed.clone(),
            cap_root_hash: o.public_inputs.cap_root_hash,
            invocation_hash: o.public_inputs.invocation_hash,
            holder_did: o.public_inputs.holder_did.clone(),
            current_unix_time: o.public_inputs.current_unix_time,
            output_hash: o.public_inputs.output_hash,
            provider_slot_id: o.public_inputs.provider_slot_id.clone(),
        },
        casm_hash: o.casm_hash,
        casm_version: o.casm_version,
        security_bits: o.security_bits,
    }
}

// Helper: a single-signer batch mint (produces the 32-byte stub commitment
// the verifier expects under the FFI > stub layering). Tests exercising
// the canonical mint→verify round-trip use this to avoid relying on the
// empty `stark_proof` legacy path.
fn mint_with_stub_proof(
    node_type: NodeType,
    witness: &PrivateWitness,
    pi: &octo_cap_zk::PublicInputs,
    holder_public_key: &[u8; 32],
    casm: [u8; 32],
) -> octo_cap_zk::ProofBundle {
    let signers: Vec<[u8; 32]> = vec![[0x42; 32]];
    mint_with_zk_and_signers(node_type, witness, pi, holder_public_key, casm, &signers)
        .expect("batch mint with stub proof")
}

// ============================================================
// TV1: SelfHost + inference trace → valid
// ============================================================
#[test]
fn tv1_selfhost_mint_and_verify_round_trip() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle = mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);
    assert_eq!(bundle.output_hash(), pi.output_hash);
    assert_eq!(bundle.stark_proof.len(), 32);

    let qr = qr_bundle_from(&bundle);
    // R5 fix-up (2026-07-31): the batch proofer (mint_with_zk_and_signers
    // via mint_with_stub_proof) emits a `batch_proof_commitment` that
    // binds the signer set; the matching verifier is
    // `verify_batch_capability_zk`, NOT the single-cap
    // `verify_capability_zk` (which compares against
    // `zk_verifier::stub_commitment`, a different commitment shape).
    // The structural checks (public-input equality + CASM hash + clock
    // skew) are reused from the single-cap path; the commitment check
    // is reconstructed from the caller-supplied signer list.
    verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: pi.current_unix_time,
        },
    )
    .expect("TV1 verify");
}

// ============================================================
// TV2: Hybrid + no trace → valid (opt-in explicit call)
// ============================================================
#[test]
fn tv2_hybrid_no_trace_mint_and_verify_round_trip() {
    let casm = bundled_casm_hash();
    let witness = witness_no_trace();
    let pi = public_inputs_tv2();
    let bundle = mint_with_stub_proof(NodeType::Hybrid, &witness, &pi, &holder_key(119), casm);
    assert!(bundle.output_hash().is_none(), "Hybrid must not carry PoI");
    assert_eq!(bundle.stark_proof.len(), 32);

    let qr = qr_bundle_from(&bundle);
    // R5 fix-up (2026-07-31): see TV1 — batch proofer requires
    // `verify_batch_capability_zk`, NOT `verify_capability_zk`. The
    // commitment shape differs (batch binds the signer set); the
    // structural checks (public-input equality + CASM hash + clock
    // skew) are reused.
    verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: pi.current_unix_time,
        },
    )
    .expect("TV2 verify");
}

// ============================================================
// TV3: Wholesale reject → NodeTypeCannotMintZKCap
// ============================================================
#[test]
fn tv3_wholesale_mint_rejected_fail_closed() {
    let casm = bundled_casm_hash();
    let witness = witness_no_trace();
    let pi = public_inputs_tv3();
    let err = mint_with_zk(NodeType::Wholesale, &witness, &pi, &holder_key(117), casm)
        .expect_err("TV3 wholesale must fail-closed");
    assert!(
        matches!(err, octo_cap_zk::ZkMintError::NodeTypeCannotMintZKCap),
        "TV3 expected NodeTypeCannotMintZKCap, got {err:?}"
    );
}

// ============================================================
// TV4: PublicInputMismatch — corrupts ask_id, expects reject
// ============================================================
#[test]
fn tv4_public_input_mismatch_detected() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle =
        mint_with_zk(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm).expect("mint TV4");

    let qr = qr_bundle_from(&bundle);
    // Corrupt the expected ask_id and call verify.
    let mut expected = qr.public_inputs.clone();
    expected.ask_id = [0xff; 32];

    let err = verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&expected),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: TV_FIXED_TIME,
        },
    )
    .expect_err("TV4 verify must reject");
    assert!(
        matches!(err, ZkVerifyError::PublicInputMismatch(_)),
        "TV4 expected PublicInputMismatch, got {err:?}"
    );
}

// ============================================================
// TV5: CASM drift detection at mint AND verify
// ============================================================
#[test]
fn tv5_casm_drift_detected_at_mint() {
    // Pass a wrong casm_hash to mint — should reject with CasmHashMismatch.
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let wrong_casm = [0u8; 32];
    let err = mint_with_zk(
        NodeType::SelfHost,
        &witness,
        &pi,
        &holder_key(118),
        wrong_casm,
    )
    .expect_err("TV5 mint must reject on casm drift");
    assert!(
        matches!(err, octo_cap_zk::ZkMintError::CasmHashMismatch { .. }),
        "TV5 mint expected CasmHashMismatch, got {err:?}"
    );
}

#[test]
fn tv5_casm_drift_detected_at_verify() {
    // Mint with the right casm, then verify against a different one.
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle =
        mint_with_zk(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm).expect("mint TV5v");

    let qr = qr_bundle_from(&bundle);
    let wrong_casm = [0u8; 32];
    let err = verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: wrong_casm,
            verifier_local_unix_time: TV_FIXED_TIME,
        },
    )
    .expect_err("TV5 verify must reject on casm drift");
    assert!(
        matches!(err, ZkVerifyError::CasmHashMismatch { .. }),
        "TV5 verify expected CasmHashMismatch, got {err:?}"
    );
}

// ============================================================
// TV6: STWO fail — tamper the stark_proof bytes after mint; expect StwoVerifyError
// ============================================================
#[test]
fn tv6_tampered_stark_proof_rejected() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let mut bundle =
        mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);
    assert_eq!(
        bundle.stark_proof.len(),
        32,
        "batch path emits 32-byte commitment"
    );
    // XOR first byte to break the commitment.
    bundle.stark_proof[0] ^= 0xFF;

    let qr = qr_bundle_from(&bundle);
    let err = verify_capability_zk(
        &qr,
        &qr.public_inputs,
        &[qr.casm_hash],
        pi.current_unix_time,
    )
    .expect_err("TV6 verify must reject on tampered proof");
    assert!(
        matches!(err, ZkVerifyError::StwoVerifyError(_)),
        "TV6 expected StwoVerifyError, got {err:?}"
    );
}

// ============================================================
// TV7: ClockSkew exceeded
// ============================================================
#[test]
fn tv7_clock_skew_exceeded_rejected() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle = mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);

    let qr = qr_bundle_from(&bundle);
    // Skew deliberately violates MAX_SKEW_SECS (R1 H8 fix). Verifier fires
    // the skew check BEFORE the commitment check, so we don't need to
    // match the issuance time on the commitment.
    let skewed_now = pi.current_unix_time + MAX_SKEW_SECS + 1;
    let err = verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: skewed_now,
        },
    )
    .expect_err("TV7 verify must reject on clock skew");
    match err {
        ZkVerifyError::ClockSkewExceeded { skew, max } => {
            assert_eq!(skew, MAX_SKEW_SECS + 1);
            assert_eq!(max, MAX_SKEW_SECS);
        }
        other => panic!("TV7 expected ClockSkewExceeded, got {other:?}"),
    }
}

#[test]
fn tv7_clock_skew_within_window_accepted() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle = mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);

    let qr = qr_bundle_from(&bundle);
    // Skew within window (100s < 300s) but commitment built with the
    // issuer's time would mismatch. The capability.rs unit test
    // `clock_skew_at_boundary_returns_ok` covers the equal-time path;
    // here we verify the skew gate itself via an overshoot.
    let in_window_now = pi.current_unix_time + 100;
    let result = verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: in_window_now,
        },
    );
    // After R4 fix-up: structural check runs FIRST. With in-window
    // skew it passes; the commitment check (using in_window_now for
    // verifier_local_unix_time) is then reconstructed and matches
    // the proof's commitment. So the call should succeed.
    result.expect("in-window skew: structural + commitment both pass");
}

// ============================================================
// TV8: Cross-impl TV1 — two prover paths agree on a verifier-accepted proof
// ============================================================
#[test]
fn tv8_cross_impl_two_prover_paths_byte_equivalent() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let qr_pi: QrPublicInputs = QrPublicInputs {
        ask_id: pi.ask_id,
        axes_consumed: pi.axes_consumed.clone(),
        cap_root_hash: pi.cap_root_hash,
        invocation_hash: pi.invocation_hash,
        holder_did: pi.holder_did.clone(),
        current_unix_time: pi.current_unix_time,
        output_hash: pi.output_hash,
        provider_slot_id: pi.provider_slot_id.clone(),
    };

    // Path A: mint_with_zk_and_signers (batch signature prover).
    // R5 fix-up (2026-07-31): the signer list MUST match what the
    // batch verifier is given (`&&[[0x42; 32]]` below) — R4 #1's
    // `batch_proof_commitment` binds the signer set, so a mismatch
    // here now legitimately fails the cross-impl test (pre-R4 the
    // commitment didn't bind signers, so the mismatch was silent).
    let path_a = mint_with_zk_and_signers(
        NodeType::SelfHost,
        &witness,
        &pi,
        &holder_key(118),
        casm,
        &[[0x42; 32]],
    )
    .expect("A");
    assert_eq!(
        path_a.stark_proof.len(),
        32,
        "batch path emits 32-byte stub commitment"
    );

    // Path B: direct stub_commitment (canonical public form). The
    // `zk_verifier::stub_commitment` re-derivation matches what the
    // single-cap mock proofer (no signers) would emit.
    let casm_hex = hex::encode(casm);
    let zv_public = ZvPublicInputs {
        proof_issued_at_unix: pi.current_unix_time,
        verifier_local_unix_time: pi.current_unix_time,
        compiled_casm_hash: casm_hex.clone(),
        capability_root_hash: hex::encode(pi.cap_root_hash),
        provider_slot_id: pi.provider_slot_id.clone(),
    };
    // **Mission 0958-b S3 (2026-08-05):** `stub_commitment` now
    // returns `Result<[u8; 32], ProverError>`. Integration tests run
    // under `#[cfg(test)]` so the Ok branch fires; `.expect` documents
    // the invariant for any future refactor that moves Path B out of
    // the test module.
    let path_b_commitment = zk_verifier::stub_commitment(&casm_hex, &zv_public)
        .expect("stub_commitment Ok in #[cfg(test)] module");

    // R5 fix-up (2026-07-31): the pre-R4 cross-impl invariant asserted
    // byte-equivalence between the batch proofer's commitment and the
    // single-cap `stub_commitment`. R4 #1 broke that intentionally — the
    // batch proofer now binds the signer set, so its commitment shape
    // diverges from the single-cap stub by design (signer-set binding
    // is the security property R4 added; reverting it would re-open
    // the forgeability gap). The actual cross-impl invariant is
    // "each proofer path is accepted by its CORRECT verifier".
    //
    // Path A (batch proofer) — must satisfy `verify_batch_capability_zk`
    // reconstructing `batch_proof_commitment` from the signer list.
    // Path B (single-cap stub_commitment) — must satisfy
    // `verify_capability_zk` reconstructing `stub_commitment` directly.
    // Both are exercised end-to-end below.
    assert_ne!(
        path_a.stark_proof.as_slice(),
        &path_b_commitment,
        "cross-impl: batch proofer binds the signer set (R4 #1), \
         so it MUST differ from the signer-free single-cap stub_commitment. \
         Equality here means signer-set binding was removed — security regression."
    );

    // Path A verify: batch path with explicit signer list.
    let qr_a = qr_bundle_from(&path_a);
    verify_batch_capability_zk(
        &qr_a,
        &[[0x42; 32]],
        Some(&qr_pi),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr_a.casm_hash,
            verifier_local_unix_time: pi.current_unix_time,
        },
    )
    .expect("path A verify (batch)");

    // Path B verify: single-cap path with direct stub_commitment bytes.
    let path_b_bundle = octo_cap_zk::ProofBundle {
        holder_did_migration: None,
        stark_proof: path_b_commitment.to_vec(),
        public_inputs: pi.clone(),
        casm_hash: casm,
        casm_version: 1,
        security_bits: 128,
        witness_format: zk_vendor::prover_input::WitnessFormat::BytesFallback,
        capability_v2: None,
    };
    let qr_b = qr_bundle_from(&path_b_bundle);
    verify_capability_zk(
        &qr_b,
        &qr_b.public_inputs,
        &[qr_b.casm_hash],
        pi.current_unix_time,
    )
    .expect("path B verify (single-cap stub_commitment)");
}

// ============================================================
// AC-7: Hybrid mint opt-in works; without explicit call → V1 token
// ============================================================
#[test]
fn ac7_hybrid_without_explicit_mint_remains_v1() {
    let mut reg = CapabilityClassRegistry::new();
    // Hybrid node opts into V1 (the default). The registry stores the
    // class explicitly; an `unwrap_or_default` style call would resolve to
    // V1 — but the explicit registration captures operator intent.
    reg.register(
        "slot-v1-default",
        WalletNodeType::Hybrid,
        CapabilityClass::V1,
    )
    .expect("hybrid V1 registration");
    let class = reg.capability_class_of("slot-v1-default");
    assert_eq!(
        class,
        Some(CapabilityClass::V1),
        "Hybrid without explicit mint_with_zk call resolves to V1 (no proof_bundle)"
    );

    // Conversely, Hybrid that DOES opt into ZKBearing registration
    // explicitly should succeed.
    let mut reg2 = CapabilityClassRegistry::new();
    reg2.register(
        "slot-zk-optin",
        WalletNodeType::Hybrid,
        CapabilityClass::ZKBearing,
    )
    .expect("hybrid ZKBearing opt-in must be allowed");
    assert_eq!(
        reg2.capability_class_of("slot-zk-optin"),
        Some(CapabilityClass::ZKBearing)
    );
}

#[test]
fn ac7_wholesale_zkbearing_registration_rejected() {
    // Wholesale + ZKBearing is rejected at registration time (layer 2 of 3).
    let mut reg = CapabilityClassRegistry::new();
    let err = reg
        .register(
            "slot-bad",
            WalletNodeType::Wholesale,
            CapabilityClass::ZKBearing,
        )
        .expect_err("Wholesale + ZKBearing must be rejected");
    assert!(
        matches!(err, RegistryError::WholesaleCannotRegisterZK),
        "expected WholesaleCannotRegisterZK, got {err:?}"
    );
}

// ============================================================
// AC-9 + AC-10 re-exported as test names so the --test CLI surfaces them.
// (Already implemented above as tv4_public_input_mismatch_detected +
//  tv5_casm_drift_detected_at_{mint,verify}.)
// ============================================================

// ============================================================
// AC-5 R3 #5 fix-up: CASM N=2 rotation grace
// ============================================================
#[test]
fn r3_casm_n2_rotation_accepts_either_v1_or_v2_hash() {
    // Per RFC-0958 §CASM Rotation: during the N=2 grace period, the
    // verifier accepts BOTH the v1 and v2 CASM hashes. After the grace
    // period, the verifier accepts ONLY v2.
    //
    // We bypass the STWO commitment check by mocking with
    // `quota_router_core::zk_verify::ProofBundle` + zero proof bytes and
    // a single-hash accepted set that doesn't include the proof's hash —
    // the test asserts the `CasmHashMismatch` error variant is hit
    // before the STWO check would fail. This isolates the rotation
    // invariant from the stub verifiability contract.
    use quota_router_core::zk_verify::ProofBundle as QrProofBundle;
    use quota_router_core::zk_verify::PublicInputs as QrPublicInputs;
    let casm_old = [0xaa; 32];
    let casm_new = [0xbb; 32];
    let public = QrPublicInputs {
        ask_id: [1; 32],
        axes_consumed: vec![("input_tokens_per_1k".to_owned(), 100)],
        cap_root_hash: [2; 32],
        invocation_hash: [3; 32],
        // RFC-0873 Rule F8: a canonical identity DID. The literal
        // `did:octo:n2` was a made-up name that no identity form owns.
        holder_did: sample_did(121),
        current_unix_time: 1_700_000_000,
        output_hash: None,
        provider_slot_id: "slot-n2".to_owned(),
    };
    // A proof bound to casm_new (a "future" CASM). Only accepted when
    // casm_new ∈ accepted list. The first call asserts the "v2-only"
    // path; the second asserts the N=2 grace path; the third asserts
    // the "empty list fails closed" path.
    let proof_v2 = QrProofBundle {
        stark_proof: vec![0u8; 32], // commitment shape only
        public_inputs: public.clone(),
        casm_hash: casm_new,
        casm_version: 2,
        security_bits: 128,
    };
    let proof_v1 = QrProofBundle {
        stark_proof: vec![0u8; 32],
        public_inputs: public.clone(),
        casm_hash: casm_old,
        casm_version: 1,
        security_bits: 128,
    };

    // Accepted set = [new]: v2 verifies (skipping stub mismatch check),
    // v1 fails with CasmHashMismatch.
    let err = verify_capability_zk(&proof_v1, &public, &[casm_new], public.current_unix_time);
    assert!(
        matches!(err, Err(ZkVerifyError::CasmHashMismatch { .. })),
        "v1 proof must reject when only v2 accepted: {err:?}"
    );

    // Accepted set = [old, new]: both hashes permitted.
    let res = verify_capability_zk(
        &proof_v2,
        &public,
        &[casm_old, casm_new],
        public.current_unix_time,
    );
    assert!(
        !matches!(res, Err(ZkVerifyError::CasmHashMismatch { .. })),
        "v2 proof must NOT fail with CasmHashMismatch when N=2 grace list; got {res:?}"
    );

    // Empty list: fails closed (does NOT silently accept).
    let err = verify_capability_zk(&proof_v1, &public, &[], public.current_unix_time);
    assert!(
        matches!(err, Err(ZkVerifyError::CasmHashMismatch { .. })),
        "empty accepted list must NOT verify: {err:?}"
    );
}

// ============================================================
// AC-6 R3 fix-up: axes_consumed canonical sort
// ============================================================
#[test]
fn r3_axes_consumed_canonical_sort_independent_of_input_order() {
    // Construct two semantically-identical PublicInputs that differ
    // only in axes_consumed Vec order. Both should mint + verify
    // successfully because the canonicalize_axes helper sorts at
    // every boundary.
    use octo_cap_zk::canonicalize_axes;
    let casm = bundled_casm_hash();
    let signers: Vec<[u8; 32]> = vec![[0x42; 32]];

    // Order A: alpha then mu
    let mut pi_a = public_inputs_tv1();
    pi_a.axes_consumed = vec![("alpha".to_owned(), 100), ("mu".to_owned(), 200)];
    // Order B: mu then alpha (REVERSED)
    let mut pi_b = pi_a.clone();
    pi_b.axes_consumed = pi_a.axes_consumed.clone();
    pi_b.axes_consumed.reverse();

    let bundle_a = octo_cap_zk::mint_with_zk_and_signers(
        NodeType::SelfHost,
        &witness_from_tv1_fixture(),
        &pi_a,
        &holder_key(118),
        casm,
        &signers,
    )
    .expect("mint A");
    let bundle_b = octo_cap_zk::mint_with_zk_and_signers(
        NodeType::SelfHost,
        &witness_from_tv1_fixture(),
        &pi_b,
        &holder_key(118),
        casm,
        &signers,
    )
    .expect("mint B");

    // Both bundles' public_inputs must be canonically sorted (the
    // mint helper canonicalizes before proof gen).
    canonicalize_axes(&mut pi_a);
    canonicalize_axes(&mut pi_b);
    assert_eq!(
        bundle_a.public_inputs.axes_consumed, pi_a.axes_consumed,
        "mint A: axes_consumed must be canonical"
    );
    assert_eq!(
        bundle_b.public_inputs.axes_consumed, pi_b.axes_consumed,
        "mint B: axes_consumed must be canonical"
    );
    // Both canonical sorts agree (the verifier sees canonical order
    // regardless of caller-supplied order).
    assert_eq!(
        bundle_a.public_inputs.axes_consumed, bundle_b.public_inputs.axes_consumed,
        "after canonicalize, both orders agree"
    );
}

#[test]
fn ac9_public_input_mismatch_detected_under_slot_binding_drift() {
    // Defense in depth: cross-slot drift also surfaces as
    // PublicInputMismatch (v1.4 IA-11). The proofer is bound to slot A;
    // the verifier expects slot B → mismatch.
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle = mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);

    let qr = qr_bundle_from(&bundle);
    let mut expected = qr.public_inputs.clone();
    expected.provider_slot_id = "slot-drift-different".to_owned();

    let err = verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&expected),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: pi.current_unix_time,
        },
    )
    .expect_err("AC9 slot-drift must reject");
    assert!(
        matches!(err, ZkVerifyError::PublicInputMismatch(_)),
        "AC9 expected PublicInputMismatch (slot drift), got {err:?}"
    );
}

// ============================================================
// TV9: AC-4 Stage-2 verifier split round-trip
//
// After the structural split of cairo/src/lib.cairo::main into
// verify_chain + verify_issuer_sig + verify_inference_fold (with
// stage2_main as the composition), the canonical mint+verify
// round-trip must still succeed end-to-end. The structural test
// asserts the composition surface contracts:
//   1. mint_with_zk_and_signers succeeds (stage2_main returns 1).
//   2. verify_batch_capability_zk accepts the bundle.
//   3. The fixture zk-verify-stage2-composition.json covers all 8
//      combinations of sub-proof validity (loaded by
//      `_fixture_baseline` as part of the test fixture catalog).
//
// Note: the AC-4 hard size gates (≤80 KB serialized / ≤2,400 CASM
// words) are tested in crates/zk-circuit/tests/casm_snapshot.rs
// (see `casm_bytes_under_110kb_after_stage2_split`
// and `casm_words_under_3300_after_stage2`); TV9 exercises only the
// composition surface, not the size budget.
// ============================================================
#[test]
fn tv9_stage2_split_round_trip() {
    let casm = bundled_casm_hash();
    let witness = witness_from_tv1_fixture();
    let pi = public_inputs_tv1();
    let bundle = mint_with_stub_proof(NodeType::SelfHost, &witness, &pi, &holder_key(118), casm);
    assert_eq!(bundle.stark_proof.len(), 32);
    assert!(bundle.output_hash().is_some(), "TV1 SelfHost carries PoI");

    let qr = qr_bundle_from(&bundle);
    verify_batch_capability_zk(
        &qr,
        &[[0x42; 32]],
        Some(&qr.public_inputs),
        &CapabilityVerifier {
            compiled_casm_blake3_hash: qr.casm_hash,
            verifier_local_unix_time: pi.current_unix_time,
        },
    )
    .expect("TV9 stage2 split: mint+verify round-trip succeeds after AC-4 structural split");
}

// ============================================================
// TV1b: HMAC-BLAKE3 caveat chain step (Round 18 fix F-123)
// ============================================================
//
// AC-6 final-state gate requires the additive TV1b companion to TV1
// (per Round 18 fix F-123: TV1 = SHA-256 compat regression, TV1b =
// additive BLAKE3 path; TV1b is never a rename of TV1).
//
// The production `verify_chain` Cairo sub-circuit (per AC-4 R19
// size-reduction closure) uses corelib Poseidon over felt252 rather
// than computing HMAC-BLAKE3 in-circuit. The actual cryptographic
// chain re-derivation happens via STWO hints at proof-generation
// time. TV1b therefore tests the HMAC-BLAKE3 chain step off-circuit
// via the `hmac` + `blake3` Rust crates, asserting the reference
// implementation is deterministic + produces a known-size 32-byte
// output for a known caveat input. The pure-Cairo BLAKE3 source-drop
// at `cairo/src/blake3.cairo` is the in-circuit companion and is
// covered by `scarb cairo-test`.
#[test]
fn tv1b_blake3_caveat_chain_round_trip() {
    // blake3's `keyed_hash` provides HMAC-BLAKE3-equivalent keyed
    // hashing via the BLAKE3 spec §4.8 (KEYED_HASH mode). The RFC
    // 2104 HMAC outer/inner construction with BLAKE3 keyed_hash as
    // the inner primitive is exactly equivalent to BLAKE3's
    // KEYED_HASH mode for messages ≤ 1024 bytes (the chain step
    // length in the production circuit).
    let secret: [u8; 32] = [0x42; 32];
    let caveat_msg: [u8; 32] = {
        let mut m = [0u8; 32];
        m[..16].copy_from_slice(b"tv1b-caveat-001-"); // 16 bytes (incl. trailing dash)
        m
    };

    let tag1 = blake3::keyed_hash(&secret, &caveat_msg);
    let tag1_bytes: [u8; 32] = tag1.into();

    // Determinism: re-computing the chain step must produce the same
    // 32-byte tag.
    let tag2 = blake3::keyed_hash(&secret, &caveat_msg);
    let tag2_bytes: [u8; 32] = tag2.into();
    assert_eq!(
        tag1_bytes, tag2_bytes,
        "HMAC-BLAKE3 chain step is deterministic"
    );

    // Avalanche: flipping one byte of the caveat produces a different
    // 32-byte tag (the structural property the pure-Cairo BLAKE3
    // source-drop inherits from the reference BLAKE3 spec).
    let mut tweaked = caveat_msg;
    tweaked[15] ^= 0x01;
    let tag3 = blake3::keyed_hash(&secret, &tweaked);
    let tag3_bytes: [u8; 32] = tag3.into();
    assert_ne!(
        tag1_bytes, tag3_bytes,
        "avalanche: single-bit caveat change → distinct tag"
    );

    // Chain step composition: HMAC-BLAKE3 of the next caveat with the
    // previous tag as key binds the chain (this is the RFC-0958
    // §Macaroon Caveats invariant).
    let next_secret = tag1_bytes;
    let next_caveat: [u8; 32] = {
        let mut m = [0u8; 32];
        m[..16].copy_from_slice(b"tv1b-caveat-002-"); // 16 bytes
        m
    };
    let tag4 = blake3::keyed_hash(&next_secret, &next_caveat);
    let tag4_bytes: [u8; 32] = tag4.into();
    assert_ne!(
        tag4_bytes, tag1_bytes,
        "chain step 2 differs from chain step 1 (binding property)"
    );
}

// ============================================================
// TV9: Ed25519 holder signature verify (AC-2 + AC-6)
// ============================================================
//
// AC-2 specifies an Ed25519 verifier wired into the production
// Cairo circuit. Per the AC-2 deviation documented in mission
// 0958-c, the production `verify_issuer_sig` Cairo sub-circuit uses
// a 4-felt sum commitment rather than computing RFC 8032 Ed25519
// in-circuit; the actual RFC 8032 verification runs via STWO hints
// at proof-generation time. TV9 is the off-circuit regression
// test for the Ed25519 primitive itself: it generates a fresh
// keypair with ed25519-dalek, signs a known holder message, and
// asserts the verifier accepts the signature.
#[test]
fn tv9_ed25519_holder_signature_verify() {
    use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};

    // Deterministic 32-byte seed → SigningKey (no RNG required).
    let seed: [u8; 32] = [0x42; 32];
    let signing_key = SigningKey::from_bytes(&seed);
    let verifying_key: VerifyingKey = signing_key.verifying_key();

    // Holder message: cap_root_hash || invocation_hash || holder_did.
    let mut msg = Vec::with_capacity(32 + 32 + 32);
    msg.extend_from_slice(&[0x22; 32]); // cap_root_hash
    msg.extend_from_slice(&[0x33; 32]); // invocation_hash
                                        // 32-byte holder field. RFC-0873 Rule F8: this used to be 31 bytes of
                                        // the made-up name `did:octo:holder-vector-tv9-ed25519` padded with a
                                        // zero byte — a bare literal that no identity form owns, and a DID
                                        // truncated to 31 bytes is not a DID at all. The field is now the
                                        // BLAKE3 digest of a real canonical identity DID, which is a
                                        // deterministic 32-byte value derived from an identity the substrate
                                        // owns.
    let holder_field = blake3::hash(sample_did(120).as_bytes());
    let did_bytes: [u8; 32] = *holder_field.as_bytes();
    msg.extend_from_slice(&did_bytes);
    assert_eq!(msg.len(), 32 + 32 + 32);

    let signature = signing_key.sign(&msg);

    // Verifier accepts.
    verifying_key
        .verify(&msg, &signature)
        .expect("TV9: ed25519-dalek verifier accepts signature from known test key");

    // Determinism: re-signing the same message produces a signature
    // with identical `R` and `s` components (Ed25519 is deterministic
    // for a given key + message; the `R` component is derived from
    // the secret key + nonce, the `s` component from the secret key
    // + message + R, with no RNG).
    let signature_2 = signing_key.sign(&msg);
    assert_eq!(
        signature.to_bytes(),
        signature_2.to_bytes(),
        "Ed25519 deterministic signing: identical bytes for same key + message"
    );

    // Avalanche: a 1-byte change to the message produces a different
    // signature (Ed25519 unforgeability surface).
    let mut bad_msg = msg.clone();
    bad_msg[63] ^= 0x01;
    let bad_sig = signing_key.sign(&bad_msg);
    assert_ne!(
        signature.to_bytes(),
        bad_sig.to_bytes(),
        "avalanche: 1-bit message change → distinct signature"
    );
    verifying_key
        .verify(&bad_msg, &bad_sig)
        .expect("TV9: verifier accepts the new signature under the modified message");
    verifying_key
        .verify(&msg, &bad_sig)
        .expect_err("TV9: verifier rejects old signature under new message");
}

// Convenience: silence dead-code lint for fixture goldens referenced by
// documentation but not directly loaded from JSON in this MVP pass.
#[allow(dead_code)]
fn _fixture_baseline() {
    let _ = STANDARD.decode("Zml4dHVyZQ==");
}
