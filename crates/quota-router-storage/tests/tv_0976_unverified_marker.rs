//! TV-0976-5 — the unverified marker survives a reopen (RFC-0976 Phase 3).
//!
//! The marker is the tree's answer to a doubt: a stored identity that no
//! key can re-derive. The row is **kept** — a holder's balance is not the
//! price of an operator's uncertainty — but it is **marked**, it is
//! **excluded from the verified aggregate**, and it is **reported**.
//!
//! These fixtures pin that lifecycle end to end against the spend ledger,
//! which is the artifact that stores an identity *and* a balance:
//!
//! - TV-0976-5a: a marked row is kept, reported with its balance, and
//!   excluded from the verified aggregate.
//! - TV-0976-5b: the marker survives a reopen — the ledger is closed and
//!   reopened, and the row is still marked, still excluded, still reported,
//!   and still holds its balance.
//! - TV-0976-5c: the three reasons are distinguished, because they are
//!   different problems with different remedies.
//! - TV-0976-5d: no path destroys a marked row.
//!
//! The reasons are the substrate's (RFC-0976 §The unverified marker); the
//! ledger's table and its report are the artifact's.

use octo_determin::Dqa;
use octo_ident::UnverifiedReason;
use quota_router_storage::stoolap_spend_ledger::StoolapSpendLedger;

/// A deterministic 32-byte key.
const KEY: [u8; 32] = [0x5A; 32];

/// A deterministic macaroon id.
const MACAROON_ID: [u8; 16] = [0x3C; 16];

/// The holder's **public key** — the one this seed derives.
///
/// The ledger's APIs take an authenticated identity, and an identity can
/// only be produced by a verification that succeeded, so the fixture
/// holds the key material rather than a made-up public key.
fn holder_public_key() -> [u8; 32] {
    octo_algo_ed25519::test_helpers::sample_public_key_for_seed(KEY)
}

/// The row's key — the DID derived from the holder's public key.
fn canonical_holder() -> String {
    octo_ident::did_forms::canonical_did_from_key(&holder_public_key())
        .as_str()
        .to_owned()
}

/// The holder's **authenticated** identity — the one the row is filed
/// under.
fn canonical_holder_identity() -> octo_ident::AuthenticatedIdentity {
    octo_algo_ed25519::test_helpers::sample_authenticated_identity_for_seed(
        KEY,
        &octo_ident::ProofPurpose::derive("unverified-marker-test/v1"),
        &octo_ident::ProofContext::new(vec![0x22; 32]),
    )
    .expect("the fixture signs")
}

fn dqa(n: i64) -> Dqa {
    Dqa::new(n, 0).expect("scale=0 always valid")
}

/// A ledger holding one seeded row of 777.
fn seeded_ledger() -> StoolapSpendLedger {
    let ledger = StoolapSpendLedger::open_in_memory().expect("open_in_memory");
    ledger
        .seed(&canonical_holder_identity(), &MACAROON_ID, dqa(777))
        .expect("seed");
    ledger
}

/// TV-0976-5a: a marked row is kept, reported with its balance, and
/// excluded from the verified aggregate.
///
/// The three effects are one effect. A row that is marked but still in the
/// aggregate is a doubt that has been **disappeared** by arithmetic; a row
/// that is marked and reported but whose balance is gone is a balance
/// destroyed by a doubt.
#[test]
fn tv_0976_5a_a_marked_row_is_kept_reported_and_excluded() {
    let ledger = seeded_ledger();

    assert!(
        ledger
            .mark_unverified(
                &canonical_holder(),
                &MACAROON_ID,
                UnverifiedReason::ContradictsItsKey
            )
            .expect("mark"),
        "the first mark is new"
    );

    // Kept: the row is still there and still holds its balance.
    assert_eq!(
        ledger
            .balance(&canonical_holder_identity(), &MACAROON_ID)
            .expect("balance read"),
        Some(dqa(777)),
        "a doubt about a spelling is not a licence to destroy a balance"
    );

    // Excluded: the verified aggregate is over the unmarked rows only.
    assert_eq!(
        ledger.verified_balance_total().expect("verified total"),
        0,
        "a marked row must not be folded into the verified aggregate"
    );
    assert_eq!(
        ledger.unverified_balance_total().expect("marked total"),
        777,
        "the marked total is reported separately, so the two cannot be confused"
    );

    // Reported: the report names the record, the reason and the balance.
    let report = ledger.unverified_report().expect("report");
    assert_eq!(report.len(), 1, "the marked row is reported");
    assert_eq!(report[0].balance, Some(777), "the report names the balance");
    let text = report[0].to_string();
    assert!(text.contains("spend_ledger"), "{text}");
    assert!(text.contains("contradicts its key"), "{text}");
    assert!(text.contains("777"), "{text}");
}

/// TV-0976-5b: the marker survives a reopen.
///
/// A marker that lives only in memory is a marker a restart erases, and a
/// doubt a restart erases is a doubt the operator never learns about. The
/// ledger is closed and reopened, and the row is still marked, still
/// excluded from the verified aggregate, and still reported.
#[test]
fn tv_0976_5b_the_marker_survives_a_reopen() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dsn = tmp.path().to_str().expect("utf8 path").to_string();

    {
        let ledger = StoolapSpendLedger::open_path(&dsn).expect("open_path");
        ledger
            .seed(&canonical_holder_identity(), &MACAROON_ID, dqa(777))
            .expect("seed");
        assert!(ledger
            .mark_unverified(
                &canonical_holder(),
                &MACAROON_ID,
                UnverifiedReason::RetiredSpelling
            )
            .expect("mark"));
        // The ledger is closed here, at the end of the block.
    }

    let ledger = StoolapSpendLedger::open_path(&dsn).expect("reopen");

    let markers = ledger.unverified_markers().expect("markers");
    assert_eq!(markers.len(), 1, "the marker survived the reopen");
    assert_eq!(markers[0].reason, UnverifiedReason::RetiredSpelling);
    assert_eq!(markers[0].artifact, StoolapSpendLedger::MARKER_ARTIFACT);

    assert_eq!(
        ledger.verified_balance_total().expect("verified total"),
        0,
        "a reopened ledger still excludes the marked row"
    );

    let report = ledger.unverified_report().expect("report");
    assert_eq!(
        report.len(),
        1,
        "a reopened ledger still reports the marked row"
    );
    assert_eq!(report[0].balance, Some(777));

    assert_eq!(
        ledger
            .balance(&canonical_holder_identity(), &MACAROON_ID)
            .expect("balance read"),
        Some(dqa(777)),
        "the marked row still holds its balance after the reopen"
    );
}

/// TV-0976-5c: the three reasons are distinguished.
///
/// They are different problems with different remedies, and a single reason
/// would hide the one that matters — the identity that contradicts its own
/// key.
#[test]
fn tv_0976_5c_the_three_reasons_are_distinguished() {
    let ledger = seeded_ledger();

    for reason in [
        UnverifiedReason::NoKeyAvailable,
        UnverifiedReason::ContradictsItsKey,
        UnverifiedReason::RetiredSpelling,
    ] {
        assert!(
            ledger
                .mark_unverified(&canonical_holder(), &MACAROON_ID, reason)
                .expect("mark"),
            "a change of reason is a new doubt, not the same one twice"
        );
    }

    let markers = ledger.unverified_markers().expect("markers");
    assert_eq!(markers.len(), 1, "one row, one mark");
    assert_eq!(
        markers[0].reason,
        UnverifiedReason::RetiredSpelling,
        "the last reason stands: a later observation is a change of what is known"
    );
}

/// TV-0976-5d: no path destroys a marked row.
///
/// The marker API has no destructive operation, and the row it names is
/// still readable and still holds its balance afterwards. A doubt is
/// resolved by an operator's decision (RFC-0976 §B4), and a decision is
/// not a deletion.
#[test]
fn tv_0976_5d_no_path_destroys_a_marked_row() {
    let ledger = seeded_ledger();
    ledger
        .mark_unverified(
            &canonical_holder(),
            &MACAROON_ID,
            UnverifiedReason::NoKeyAvailable,
        )
        .expect("mark");

    // Clearing the marker is the adjudicated path, and it touches the
    // marker only.
    assert!(ledger
        .clear_unverified(&canonical_holder(), &MACAROON_ID)
        .expect("clear"));
    assert!(
        ledger.unverified_markers().expect("markers").is_empty(),
        "the doubt is over"
    );
    assert_eq!(
        ledger
            .balance(&canonical_holder_identity(), &MACAROON_ID)
            .expect("balance read"),
        Some(dqa(777)),
        "clearing a marker does not touch the row"
    );
    assert_eq!(
        ledger.verified_balance_total().expect("verified total"),
        777,
        "an adjudicated row rejoins the verified aggregate"
    );
}
