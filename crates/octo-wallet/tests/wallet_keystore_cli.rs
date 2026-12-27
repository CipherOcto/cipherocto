//! CLI integration tests for `octo-wallet export` / `import` (mission
//! 0102-a §Starkli-compat keystore: the `import` and `export` subcommands
//! previously existed only as lines in the module doc comment).
//!
//! The passphrase travels on stdin (`--passphrase-stdin`), never argv.

use assert_cmd::Command;
use predicates::prelude::*;

const BIN: &str = env!("CARGO_BIN_EXE_octo-wallet");
const PASSPHRASE: &str = "correct horse battery staple";

fn octo_wallet() -> Command {
    Command::new(BIN)
}

#[test]
fn export_then_import_recovers_the_same_seed() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let seed_path = tmp.path().join("identity.seed");
    let keystore = tmp.path().join("keystore.json");
    let imported = tmp.path().join("imported.seed");

    octo_wallet()
        .args(["init", "--node-type", "self-host", "--seed-out"])
        .arg(&seed_path)
        .assert()
        .success();

    octo_wallet()
        .args(["export", "--to", "starkli", "--out"])
        .arg(&keystore)
        .arg("--seed")
        .arg(&seed_path)
        .arg("--passphrase-stdin")
        .write_stdin(format!("{PASSPHRASE}\n"))
        .assert()
        .success()
        .stderr(predicate::str::contains("exported keystore"));
    assert!(keystore.exists(), "keystore file written");

    octo_wallet()
        .args(["import", "--from", "starkli", "--path"])
        .arg(&keystore)
        .arg("--seed-out")
        .arg(&imported)
        .arg("--passphrase-stdin")
        .write_stdin(format!("{PASSPHRASE}\n"))
        .assert()
        .success()
        .stderr(predicate::str::contains("imported identity"));

    let original = std::fs::read(&seed_path).expect("read original seed");
    let recovered = std::fs::read(&imported).expect("read imported seed");
    assert_eq!(recovered, original, "import must recover the exact seed");
}

#[test]
fn import_with_wrong_passphrase_fails() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let seed_path = tmp.path().join("identity.seed");
    let keystore = tmp.path().join("keystore.json");
    let imported = tmp.path().join("imported.seed");

    octo_wallet()
        .args(["init", "--node-type", "self-host", "--seed-out"])
        .arg(&seed_path)
        .assert()
        .success();

    octo_wallet()
        .args(["export", "--to", "starkli", "--out"])
        .arg(&keystore)
        .arg("--seed")
        .arg(&seed_path)
        .arg("--passphrase-stdin")
        .write_stdin(format!("{PASSPHRASE}\n"))
        .assert()
        .success();

    octo_wallet()
        .args(["import", "--from", "starkli", "--path"])
        .arg(&keystore)
        .arg("--seed-out")
        .arg(&imported)
        .arg("--passphrase-stdin")
        .write_stdin("wrong passphrase entirely\n")
        .assert()
        .failure()
        .stderr(predicate::str::contains("error:"));
    assert!(!imported.exists(), "no seed written on failure");
}
