//! Integration tests — `octo identity` + `octo whoami`.
//!
//! Per mission `0011-identity-commands` §Acceptance Criteria. 8 test vectors
//! (TV-ID1..TV-ID8). Substrate (`octo-wallet`) is currently a stub that
//! returns `WalletError::NotActive` from every store call, so the success
//! paths (TV-ID1, TV-ID8) cannot be fully exercised at this RFC stage —
//! the CLI exercises the stub failure paths instead. Substrate-land TV
//! variants (TV-ID5/6/7) depend on specific lifecycle states + HSM
//! conditions that the stub cannot yet synthesize; those TV are adapted to
//! assert the CLI-shape contract (exit code, stderr surface) rather than
//! the substrate-state contract.

use assert_cmd::Command;

fn octo() -> Command {
    Command::cargo_bin("octo").expect("cargo_bin octo")
}

// ---------------------------------------------------------------------------
// TV-ID1: `octo whoami` (substrate stub → NoActiveIdentity → exit 2)
// ---------------------------------------------------------------------------

#[test]
fn tv_id1_whoami_no_active_identity() {
    // Substrate stub: `WalletStore::try_active_identity` returns
    // `WalletError::NotActive { current_state: Designated }`. CLI maps to
    // `OctoCliError::NoActiveIdentity` → exit 2.
    let output = octo().args(["--json", "whoami"]).output().expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (NoActiveIdentity), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("active identity")
            || stderr.to_lowercase().contains("identity"),
        "stderr should mention identity, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID2: `octo identity show did:octo:nonexistent` → exit 4
// ---------------------------------------------------------------------------

#[test]
fn tv_id2_identity_show_not_found() {
    // The CLI passes the explicit DID to `identity_record_fn`; substrate
    // stub returns `NotActive` for unknown DIDs, which the CLI maps to
    // `IdentityNotFound` → exit 4.
    let output = octo()
        .args(["--json", "identity", "show", "did:octo:nonexistent"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(4),
        "expected exit 4 (IdentityNotFound), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("identity not found"),
        "stderr should contain 'identity not found', got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID3: `octo identity rotate` without --confirm → ConfirmationRequired
// ---------------------------------------------------------------------------

#[test]
fn tv_id3_identity_rotate_confirm_required() {
    // Human mode + no `--confirm` + no `--dry-run` → ConfirmationRequired
    // (exit 2, POSIX usage-error convention).
    let output = octo().args(["identity", "rotate"]).output().expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (ConfirmationRequired), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("confirm") || stderr.to_lowercase().contains("confirmation"),
        "stderr should mention confirmation, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID4: no `--grace-hours` flag exposed by clap
// ---------------------------------------------------------------------------

#[test]
fn tv_id4_identity_rotate_grace_hours_flag_absent() {
    // Substrate hard-codes 24h grace via `ROTATION_GRACE_PERIOD_SECS`; the
    // CLI does NOT expose `--grace-hours`. Passing it must be rejected by
    // clap (exit 2 usage error). Even without `--grace-hours`, the stub
    // substrate will return NoActiveIdentity → exit 2 from the failure
    // path; the meaningful assertion is that clap rejects the unknown flag.
    let output = octo()
        .args(["identity", "rotate", "--confirm", "--grace-hours", "12"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (clap rejects --grace-hours), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("grace-hours")
            || stderr.to_lowercase().contains("unexpected")
            || stderr.to_lowercase().contains("unrecognized"),
        "clap should reject --grace-hours, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID5: `octo identity revoke --reason ...` (adapted — stub returns
// NoActiveIdentity instead of AlreadyRevoked)
// ---------------------------------------------------------------------------

#[test]
fn tv_id5_identity_revoke_no_active_identity() {
    // Substrate stub cannot synthesize the Revoked state needed for the
    // canonical `AlreadyRevoked` exit 6 path. Adapted assertion: the
    // command passes the confirmation gate (because --confirm is
    // present), then substrate returns NotActive
    // → CLI exit 2. The meaningful contract is that --reason is required
    // by clap (absence → clap usage error).
    let output = octo()
        .args(["identity", "revoke", "--confirm", "--reason", "test"])
        .output()
        .expect("run");
    assert!(
        output.status.code() == Some(2),
        "expected exit 2 (NoActiveIdentity or clap), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("identity"),
        "stderr should mention identity, got: {stderr}",
    );
}

// Verify --reason is REQUIRED — absence → clap rejects.
#[test]
fn tv_id5b_identity_revoke_reason_required() {
    let output = octo()
        .args(["identity", "revoke", "--confirm"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (clap: --reason required), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("reason") || stderr.to_lowercase().contains("required"),
        "clap should flag --reason as required, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID6: `octo identity rotate` while wallet in Rotating → AlreadyRotating
// (adapted — stub returns NoActiveIdentity; the meaningful contract is that
// the rotation gate is past `require_confirm`)
// ---------------------------------------------------------------------------

#[test]
fn tv_id6_identity_rotate_passes_confirmation_gate() {
    // With --confirm, require_confirm passes and
    // execution reaches the substrate call. The substrate stub returns
    // NotActive → NoActiveIdentity → exit 2. The meaningful contract here
    // is that the gate is past (i.e., we are NOT seeing ConfirmationRequired).
    let output = octo()
        .args(["identity", "rotate", "--confirm"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (NoActiveIdentity), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.to_lowercase().contains("confirmation required"),
        "should be past confirmation gate, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID7: HSM unavailable → exit 5
// (adapted — stub returns NotActive, not HsmUnavailable)
// ---------------------------------------------------------------------------

#[test]
fn tv_id7_identity_rotate_no_active_identity() {
    // HSM unavailable cannot be triggered without an HSM adapter wired up.
    // Substrate stub returns NotActive → NoActiveIdentity. The meaningful
    // contract here is that the error surfaced is an `identity`-related
    // exit code, not the HSM class.
    let output = octo()
        .args(["identity", "rotate", "--confirm"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (NoActiveIdentity), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("identity"),
        "stderr should mention identity, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID8: `--dry-run` bypasses confirmation gate
// ---------------------------------------------------------------------------

#[test]
fn tv_id8_identity_rotate_dry_run_bypasses_confirmation() {
    // With --dry-run, require_confirm returns Ok(()) without --confirm.
    // Substrate stub then returns NotActive → exit 2. The meaningful
    // contract is that the confirmation gate did NOT fire (would have been
    // exit 2 with stderr containing "confirmation required"; instead we
    // see the substrate "no active identity" message).
    let output = octo()
        .args(["identity", "rotate", "--dry-run"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (NoActiveIdentity past dry-run gate), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.to_lowercase().contains("confirmation required"),
        "dry-run must bypass confirmation gate, got: {stderr}",
    );
    assert!(
        stderr.to_lowercase().contains("active identity")
            || stderr.to_lowercase().contains("identity"),
        "stderr should reflect substrate stub failure, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// Clap surface — verify the binary parses the surface
// ---------------------------------------------------------------------------

/// TV-ID14 — `octo identity list` reports the **marked** records.
///
/// RFC-0976 Rule G7: a stored identity that cannot be derived is marked,
/// kept, excluded from the verified set, and **reported**. The report
/// reaches the operator through the inventory command, because the
/// inventory is where an operator looks to see what the wallet holds.
///
/// The fixture is a **version-1** index whose record carries a 48-byte
/// key: no identity form is defined for a key of that width (RFC-0873
/// A1.1 as amended by RFC-0976), so the migration marks the record and
/// continues.
#[test]
fn tv_id14_identity_list_reports_the_marked_records() {
    let home = std::env::temp_dir().join(format!("octo-cli-marked-{}", std::process::id()));
    std::fs::create_dir_all(&home).expect("create the home");
    let wide: Vec<u8> = vec![0x77u8; 48];
    let did = format!(
        "did:octo:{}",
        wide.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let index = serde_json::json!({
        "version": 1,
        "active_did": null,
        "records": [{
            "did": did,
            "pubkey_bytes": wide,
            "lifecycle": 1,
            "hsm_slot": null,
            "registered_at_unix": 1_700_000_000i64,
            "rotation_history": [],
            "deprecated": false,
            "verification_method_id": null,
        }],
    });
    // The wallet lives at `$OCTO_HOME/wallet`.
    let wallet = home.join("wallet");
    std::fs::create_dir_all(&wallet).expect("create the wallet root");
    std::fs::write(
        wallet.join("store.json"),
        serde_json::to_vec_pretty(&index).expect("serialize the fixture"),
    )
    .expect("write the fixture");

    let output = octo()
        .env("OCTO_HOME", &home)
        .args(["--json", "identity", "list"])
        .output()
        .expect("run identity list");
    assert_eq!(
        output.status.code(),
        Some(0),
        "the list succeeds: {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let envelope: serde_json::Value = serde_json::from_str(&stdout).expect("the envelope is JSON");
    assert_eq!(
        envelope["command"], "octo.identity.list.v2",
        "the envelope names its version: {stdout}"
    );
    let unverified = envelope["payload"]["unverified"]
        .as_array()
        .expect("the payload carries the marked records");
    assert_eq!(
        unverified.len(),
        1,
        "the doubtful record is reported: {stdout}"
    );
    assert_eq!(
        unverified[0]["reason"], "NoKeyAvailable",
        "the reason names the classification: {stdout}"
    );
    assert_eq!(
        unverified[0]["did"],
        did.as_str(),
        "the report names the record: {stdout}"
    );

    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn clap_help_parses() {
    // Sanity check: `--help` produces clap output (exit 0).
    octo().arg("--help").assert().success();
}

// ---------------------------------------------------------------------------
// TV-ID9: pastejacking-defense stderr echo (R1 review CORR-12)
// ---------------------------------------------------------------------------

#[test]
fn tv_id9_rotate_emits_canonical_stderr_echo() {
    // With `--dry-run`, the rotate handler must echo the canonical
    // payload to stderr before substrate call (pastejacking defense per
    // RFC-0011 §Security Considerations 1a). `--dry-run` bypasses the confirmation gate so
    // the handler runs to the echo point.
    let output = octo()
        .args(["--json", "identity", "rotate", "--dry-run"])
        .output()
        .expect("run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("would rotate: old_did="),
        "stderr must contain canonical payload echo for rotate, got: {stderr}",
    );
}

#[test]
fn tv_id10_revoke_emits_canonical_stderr_echo() {
    // Same pastejacking-defense contract for revoke. `--dry-run` skips
    // the confirmation gate AND the empty-reason check (the empty-reason
    // check fires BEFORE the dry-run gate per the handler order).
    let output = octo()
        .args([
            "--json",
            "identity",
            "revoke",
            "--reason",
            "test",
            "--dry-run",
        ])
        .output()
        .expect("run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("would revoke: did=") && stderr.contains("reason=test"),
        "stderr must contain canonical payload echo for revoke, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID11: empty --reason rejected (R1 review CORR-19)
// ---------------------------------------------------------------------------

#[test]
fn tv_id11_revoke_empty_reason_rejected() {
    // Clap accepts `--reason ""` (empty string passes clap's String
    // validator). The handler's post-clap check must reject it.
    //
    // R25 fix: supply both `--confirm` AND `--confirm-acknowledge`
    // (R20 Lens-2 F7 two-step pastejacking gate for human mode — only
    // `--confirm` is no longer sufficient in human mode).
    let output = octo()
        .args([
            "identity",
            "revoke",
            "--reason",
            "",
            "--confirm",
            "--confirm-acknowledge",
        ])
        .output()
        .expect("run");
    // R23: this asserted exit 64, when an empty operator-supplied
    // `--reason` collapsed into `Internal` because the `From<WalletError>`
    // table had no arm for the reason-guard family. 0011-x added
    // `ReasonContainsControlChars` / `ReasonTooLong -> InvalidReason`
    // (exit 2), so the code now reports the true class: invalid
    // operator input, not an internal fault. The vector's claim is
    // unchanged — the empty reason is REJECTED — and the exit it pins
    // is the corrected one.
    assert_eq!(
        output.status.code(),
        Some(2),
        "expected exit 2 (InvalidReason: reason must be non-empty), got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_lowercase().contains("reason"),
        "stderr must mention reason, got: {stderr}",
    );
}

// ---------------------------------------------------------------------------
// TV-ID12: auditor mode blocked for read-only identity commands (CORR-08)
// ---------------------------------------------------------------------------

#[test]
fn tv_id12_auditor_mode_blocks_whoami() {
    let output = octo()
        .args(["--mode", "auditor", "--json", "whoami"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "auditor must be blocked from whoami, got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("auditor mode is read-only"),
        "stderr must mention auditor denial for whoami block, got: {stderr}",
    );
}

#[test]
fn tv_id13_auditor_mode_blocks_identity_show() {
    let output = octo()
        .args(["--mode", "auditor", "--json", "identity", "show"])
        .output()
        .expect("run");
    assert_eq!(
        output.status.code(),
        Some(2),
        "auditor must be blocked from identity show, got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn clap_identity_help_parses() {
    octo().args(["identity", "--help"]).assert().success();
}

#[test]
fn clap_identity_show_help_parses() {
    octo()
        .args(["identity", "show", "--help"])
        .assert()
        .success();
}

#[test]
fn clap_identity_rotate_help_parses() {
    octo()
        .args(["identity", "rotate", "--help"])
        .assert()
        .success();
}

#[test]
fn clap_identity_revoke_help_parses() {
    octo()
        .args(["identity", "revoke", "--help"])
        .assert()
        .success();
}

// ---------------------------------------------------------------------------
// Canonical-but-blocked fixtures (TV-ID5/6/7 happy + HSM paths).
//
// The adapted tests above (TV-ID5, TV-ID6, TV-ID7) assert the CLI-shape
// contract against the substrate stub. The canonical substrate-state
// contracts depend on lifecycle-state + HSM-failure synthesis that the
// stub wallet cannot yet produce; these fixtures pin what the canonical
// assertions WILL assert when the substrate amendment lands so the
// unignore moment is visible. Each fixture is `#[ignore]`d and labeled
// `adapted` so `cargo test -- --ignored` surfaces the unignore work.
// ---------------------------------------------------------------------------

/// Canonical TV-ID5: `octo identity revoke` against a `Revoked` identity
/// → `AlreadyRevoked` (exit 6) per RFC-0011 §Exit Codes. The
/// stub cannot synthesize `Revoked` so the adapted TV-ID5 above asserts
/// the CLI-shape contract (NoActiveIdentity) instead.
#[test]
#[ignore = "adapted; stub cannot synthesize Revoked state; revert when wallet substrate amendment lands"]
fn tv_id5_canonical_revoke_already_revoked_exits_6() {
    octo()
        .args(["identity", "revoke", "--confirm", "--reason", "test"])
        .assert()
        .code(6);
}

/// Canonical TV-ID6: `octo identity rotate` against a `Rotating`
/// identity → `AlreadyRotating` (exit 3). The stub cannot synthesize
/// `Rotating` so the adapted TV-ID6 above asserts the
/// confirmation-gate-passes contract instead.
#[test]
#[ignore = "adapted; stub cannot synthesize Rotating state; revert when wallet substrate amendment lands"]
fn tv_id6_canonical_rotate_already_rotating_exits_3() {
    octo()
        .args(["identity", "rotate", "--confirm"])
        .assert()
        .code(3);
}

/// Canonical TV-ID7: `octo identity rotate` against an HSM transport
/// failure → `HsmUnavailable` (exit 5). The stub cannot synthesize an
/// HSM transport failure so the adapted TV-ID7 above asserts the
/// substrate-NotActive contract instead.
#[test]
#[ignore = "adapted; stub cannot synthesize Hsm transport failure; revert when HSM substrate amendment lands"]
fn tv_id7_canonical_rotate_hsm_unavailable_exits_5() {
    octo()
        .args(["identity", "rotate", "--confirm"])
        .assert()
        .code(5);
}
