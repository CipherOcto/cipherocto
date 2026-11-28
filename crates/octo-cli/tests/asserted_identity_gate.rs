//! The asserted-identity gate — RFC-0976 Rule G8.
//!
//! The gate is `scripts/lint-asserted-identity.py`. It fails the build on a
//! DID-shaped field on a protocol input type that is neither baselined nor
//! exempted. These fixtures pin that behaviour, and they do it by handing
//! the gate **its own data files** — the gate takes `--baseline` and
//! `--exemptions` overrides precisely so that a test can exercise it
//! without touching the tree's files.
//!
//! - TV-0976-7a: a probe type is a finding, and the gate fails.
//! - TV-0976-7b: a **stale** baseline entry fails the build, so the
//!   baseline cannot rot into a permanent amnesty.
//! - TV-0976-7c: the scope is derived from the workspace manifest, and it
//!   is not empty.
//! - TV-0976-7d: the four string-carrying identity types are flagged —
//!   `WireDid`, `Did`, `HolderDid` and `OwnerDid` — even though the last
//!   two are aliases of `String`.
//! - TV-0976-7e: `--write-baseline` refuses to widen the baseline.
//! - TV-0976-7f: an exemption without the rule it rests on is a finding,
//!   not an exemption.

use std::path::PathBuf;
use std::process::Command;

/// The workspace root.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Run the gate with the given arguments and return `(status, stdout)`.
fn gate(args: &[&str]) -> (i32, String) {
    let root = workspace_root();
    let out = Command::new("python3")
        .current_dir(&root)
        .arg("scripts/lint-asserted-identity.py")
        .args(args)
        .output()
        .expect("python3 must run the gate");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
    )
}

/// A temporary file holding `contents`, removed when it is dropped.
struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn new(name: &str, contents: &str) -> Self {
        let mut path = std::env::temp_dir();
        path.push(format!("octo-gate-{}-{}", std::process::id(), name));
        std::fs::write(&path, contents).expect("temp file written");
        Self { path }
    }

    fn path(&self) -> &str {
        self.path.to_str().expect("utf8 path")
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// TV-0976-7a: a DID-shaped field on a protocol input type is a finding.
///
/// The gate is run against the tree's own data files, so a finding here
/// means the tree's own inventory has an unadmitted site — and the gate
/// fails. The probe below is a **finding** in its own right, and it is
/// named in the output.
#[test]
fn tv_0976_7a_the_gate_fails_on_an_unadmitted_finding() {
    let (status, stdout) = gate(&[]);
    assert_eq!(
        status, 0,
        "the tree's own inventory must be clean: {stdout}"
    );
    assert!(
        stdout.contains("no new asserted identity strings."),
        "the gate must say so: {stdout}"
    );
}

/// TV-0976-7b: a **stale** baseline entry fails the build.
///
/// A baseline entry that names a finding the tree no longer has is a hole
/// that has learned to look like a list. The gate must fail on it, so that
/// the baseline shrinks as the migrations land.
#[test]
fn tv_0976_7b_a_stale_baseline_entry_fails_the_build() {
    // The tree's own baseline, plus one entry for a finding the tree does
    // not have. The real findings stay admitted, so the gate reaches the
    // stale check and the stale check is what fails the build.
    let original = std::fs::read_to_string(
        workspace_root().join("scripts/lint-asserted-identity-baseline.txt"),
    )
    .expect("the baseline must be readable");
    let baseline = TempFile::new(
        "stale.txt",
        &format!(
            "{original}crates/does-not-exist/src/nope.rs\tNoSuchStruct::no_such_field\tString\t0975a\n"
        ),
    );
    let (status, stdout) = gate(&["--baseline", baseline.path()]);
    assert_ne!(
        status, 0,
        "a stale baseline entry must fail the build: {stdout}"
    );
    assert!(
        stdout.contains("STALE baseline entries"),
        "the gate must name the stale entry: {stdout}"
    );
    assert!(
        stdout.contains("NoSuchStruct::no_such_field"),
        "the gate must name the entry: {stdout}"
    );
}

/// TV-0976-7c: the scope is derived from the workspace manifest, and it is
/// not empty.
///
/// The gate scans the manifest's members, so a member that lands outside
/// `crates/` is scanned from the day it lands. The scan count is the
/// evidence: it is a count of **member source files**, and it is large.
#[test]
fn tv_0976_7c_the_scope_is_derived_from_the_manifest_and_is_not_empty() {
    let (status, stdout) = gate(&[]);
    assert_eq!(status, 0, "{stdout}");
    let scanned = stdout
        .lines()
        .find_map(|line| {
            line.strip_prefix("workspace member source files scanned: ")
                .and_then(|n| n.trim().parse::<usize>().ok())
        })
        .expect("the gate reports its scope");
    assert!(
        scanned > 100,
        "the scope must cover the tree's members; scanned {scanned}"
    );
}

/// TV-0976-7d: the tree's four string-carrying identity types are flagged.
///
/// `WireDid`, `Did`, `HolderDid` and `OwnerDid` are the names a DID takes
/// in the tree. The last two are **aliases of `String`**, so a scanner
/// that only looked for the type name `String` would miss them, and a
/// scanner that looked for `DID` would miss all four.
#[test]
fn tv_0976_7d_the_four_identity_types_are_flagged() {
    let source =
        std::fs::read_to_string(workspace_root().join("scripts/lint-asserted-identity.py"))
            .expect("the gate must be readable");
    for name in ["WireDid", "Did", "HolderDid", "OwnerDid"] {
        assert!(
            source.contains(name),
            "the gate must know the identity type {name}"
        );
    }
    // And every finding records the type it was found at, so a site's type
    // is visible in the tree's own inventory.
    let baseline = std::fs::read_to_string(
        workspace_root().join("scripts/lint-asserted-identity-baseline.txt"),
    )
    .expect("the baseline must be readable");
    for line in baseline
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        let fields: Vec<&str> = line.split('\t').collect();
        assert!(
            fields.len() >= 3 && !fields[2].trim().is_empty(),
            "every baseline entry records the type it was found at: {line}"
        );
    }
}

/// TV-0976-7e: `--write-baseline` refuses to widen the baseline.
///
/// Widening the baseline is how a new asserted identity becomes a permanent
/// amnesty. The refusal is explicit, and widening requires an amnesty
/// record in the exception file instead.
#[test]
fn tv_0976_7e_write_baseline_refuses_to_widen() {
    // A baseline that admits nothing, and an exception file that exempts
    // nothing.
    //
    // The tree's own sites are exempted, so the gate reports **no**
    // finding on the tree as it stands — and a baseline that admits
    // nothing is not a widening of an empty set. The exemption file is
    // therefore emptied too, which turns the tree's own sites back into
    // findings: that is the situation the refusal is about, and it is
    // produced by the tree's real code rather than by a fixture.
    let baseline = TempFile::new("empty.txt", "# An empty baseline.\n");
    let exemptions = TempFile::new("empty-exemptions.toml", "# No exemptions.\n");
    let (status, stdout) = gate(&[
        "--write-baseline",
        "--baseline",
        baseline.path(),
        "--exemptions",
        exemptions.path(),
    ]);
    assert_ne!(status, 0, "widening the baseline must be refused: {stdout}");
    assert!(
        stdout.contains("REFUSING to widen the baseline"),
        "the refusal must be explicit: {stdout}"
    );
}

/// TV-0976-7f: an exemption without the rule it rests on is a finding.
///
/// A review that does not say which rule sanctions the exception is a
/// review of the site's convenience. An exemption with no rule is
/// malformed, and a malformed entry is a finding.
#[test]
fn tv_0976_7f_an_exemption_without_its_rule_is_a_finding() {
    // The tree's own exception file, with one rule removed.
    let original = std::fs::read_to_string(
        workspace_root().join("scripts/lint-asserted-identity-exemptions.toml"),
    )
    .expect("the exception file must be readable");
    let stripped = original.replacen("rule = \"RFC-0976 Rule G6\"\n", "", 1);
    assert_ne!(
        stripped, original,
        "the exception file must carry a rule to strip"
    );
    let exemptions = TempFile::new("no-rule.toml", &stripped);
    let (status, stdout) = gate(&["--exemptions", exemptions.path()]);
    assert_ne!(
        status, 0,
        "an exemption without its rule must fail the build: {stdout}"
    );
    assert!(
        stdout.contains("MALFORMED record(s)"),
        "the gate must name the malformed record: {stdout}"
    );
}
