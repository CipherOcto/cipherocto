//! RFC-0984 §Test Vectors — one behaviour vector per canonical retention
//! policy.
//!
//! Each vector supplies a stored document (or stored state), an incoming
//! document, and the expected outcome of the policy's pure
//! [`EpochRetentionPolicy::admit`] — no storage, clock or randomness. Each
//! expected outcome turns on what separates its policy from the other three:
//!
//! - TV-0984-1 `METHOD_SET_ONLY`: `ReportsOnly` / `Unretained`, admits
//!   `Admitted` on input the other three refuse or mark.
//! - TV-0984-2 `DOCUMENT_HIGH_WATER`: `Refuses` / `Marked`, refuses a lowered
//!   document high-water entry with `EpochEvicted`.
//! - TV-0984-3 `APPEND_ONLY_LEDGER`: `Refuses` / `Ledgered`, refuses an
//!   incoming epoch the ledger already retains with `EpochReused`.
//! - TV-0984-4 `MARK_AND_REPORT`: `ReportsOnly`, delegates its strength to the
//!   wrapped medium and converts the wrapped medium's refusal into the
//!   medium's mark, declaring the union of every canonical medium's gaps.

use std::sync::Arc;

use octo_ident::operational_key::OperationalPurpose;
use octo_ident::{
    AlgorithmId, AppendOnlyLedger, CustodyPosture, DidDocument, DocumentHighWater,
    EnforcementClass, EpochAdmission, EpochAdmissionInput, EpochRetentionError,
    EpochRetentionPolicy, EpochRetentionPolicyId, MarkAndReport, MethodSetOnly, RetentionGap,
    RetentionHighWater, RetentionMark, RetentionStrength, VerificationMethod, VerificationMethodId,
};

fn high_water(purpose: &str, high_epoch: u64) -> RetentionHighWater {
    RetentionHighWater {
        purpose: purpose.to_owned(),
        high_epoch,
    }
}

fn derived_method(id: u8, epoch: u64) -> VerificationMethod {
    VerificationMethod::derived(
        VerificationMethodId::from_bytes([id; 16]),
        AlgorithmId::derive("ed25519"),
        vec![id; 32],
        OperationalPurpose::EnvelopeSign,
        epoch,
        CustodyPosture::Software,
    )
}

fn doc(high_water: Vec<RetentionHighWater>, methods: Vec<VerificationMethod>) -> DidDocument {
    DidDocument {
        public_key: [0xAA; 32],
        revoked: false,
        verification_methods: methods,
        retention_high_water: high_water,
        ..Default::default()
    }
}

/// TV-0984-1 — `METHOD_SET_ONLY` (`0x0001`).
///
/// Stored state: high-water `"envelope-sign" = 9`, derived method epoch 9, and
/// a ledger retaining epoch 9. Incoming: high-water lowered to 1 while keeping
/// the epoch-9 derived method. `METHOD_SET_ONLY` retains nothing, so it cannot
/// detect either the reuse or the eviction and returns a plain `Admitted` —
/// not `AdmittedWithMark`. The same input is refused by `DOCUMENT_HIGH_WATER`
/// (`EpochEvicted { epoch: 9 }`) and `APPEND_ONLY_LEDGER`
/// (`EpochReused { epoch: 9 }`), and marked by `MARK_AND_REPORT`.
#[test]
fn tv_0984_1_method_set_only_vector() {
    let policy = MethodSetOnly;
    assert_eq!(policy.id(), EpochRetentionPolicyId::METHOD_SET_ONLY);
    assert_eq!(policy.enforcement(), EnforcementClass::ReportsOnly);
    assert_eq!(policy.strength(), RetentionStrength::Unretained);
    assert_eq!(
        policy.does_not_protect_against(),
        &[RetentionGap::EvictedEpochReuse, RetentionGap::RecordLoss]
    );

    let stored = doc(
        vec![high_water("envelope-sign", 9)],
        vec![derived_method(2, 9)],
    );
    let incoming = doc(
        vec![high_water("envelope-sign", 1)],
        vec![derived_method(3, 9)],
    );
    let retained = [9u64];
    let input = EpochAdmissionInput {
        stored: Some(&stored),
        incoming: &incoming,
        retained_epochs: &retained,
    };

    assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));

    // The same input separates this policy from the other three.
    assert_eq!(
        DocumentHighWater.admit(&input),
        Err(EpochRetentionError::EpochEvicted { epoch: 9 })
    );
    assert_eq!(
        AppendOnlyLedger.admit(&input),
        Err(EpochRetentionError::EpochReused { epoch: 9 })
    );
    assert_eq!(
        MarkAndReport::new(Arc::new(DocumentHighWater)).admit(&input),
        Ok(EpochAdmission::AdmittedWithMark {
            mark: RetentionMark {
                epoch: 9,
                gap: RetentionGap::RecordLoss,
            },
        })
    );
}

/// TV-0984-2 — `DOCUMENT_HIGH_WATER` (`0x0002`).
///
/// Stored state: high-water `"envelope-sign" = 9`. Incoming: high-water
/// lowered to 5. The document-carried bounded refuses the lowering as an
/// eviction of epoch 9. `METHOD_SET_ONLY` and `APPEND_ONLY_LEDGER` see no
/// derived-method epoch in this input and admit it; `MARK_AND_REPORT` wrapping
/// this medium turns the refusal into a `RecordLoss` mark at epoch 9.
#[test]
fn tv_0984_2_document_high_water_vector() {
    let policy = DocumentHighWater;
    assert_eq!(policy.id(), EpochRetentionPolicyId::DOCUMENT_HIGH_WATER);
    assert_eq!(policy.enforcement(), EnforcementClass::Refuses);
    assert_eq!(policy.strength(), RetentionStrength::Marked);
    assert_eq!(
        policy.does_not_protect_against(),
        &[RetentionGap::RecordLoss, RetentionGap::WholeChainRewrite]
    );

    let stored = doc(vec![high_water("envelope-sign", 9)], vec![]);
    let incoming = doc(vec![high_water("envelope-sign", 5)], vec![]);
    let input = EpochAdmissionInput {
        stored: Some(&stored),
        incoming: &incoming,
        retained_epochs: &[],
    };

    assert_eq!(
        policy.admit(&input),
        Err(EpochRetentionError::EpochEvicted { epoch: 9 })
    );

    // The same input separates this medium from the other two and the
    // outcome modifier.
    assert_eq!(MethodSetOnly.admit(&input), Ok(EpochAdmission::Admitted));
    assert_eq!(AppendOnlyLedger.admit(&input), Ok(EpochAdmission::Admitted));
    assert_eq!(
        MarkAndReport::new(Arc::new(DocumentHighWater)).admit(&input),
        Ok(EpochAdmission::AdmittedWithMark {
            mark: RetentionMark {
                epoch: 9,
                gap: RetentionGap::RecordLoss,
            },
        })
    );
}

/// TV-0984-3 — `APPEND_ONLY_LEDGER` (`0x0003`).
///
/// Stored state: a document with no derived method, and a ledger retaining
/// epochs 4 and 7. Incoming: a derived method at epoch 7, which the ledger
/// already holds. The ledger policy refuses it as a reuse. No document
/// high-water entry exists, so `DOCUMENT_HIGH_WATER` has nothing to refuse;
/// `METHOD_SET_ONLY` admits it; `MARK_AND_REPORT` wrapping the ledger turns the
/// refusal into an `EvictedEpochReuse` mark at epoch 7 and keeps the ledger's
/// strength.
#[test]
fn tv_0984_3_append_only_ledger_vector() {
    let policy = AppendOnlyLedger;
    assert_eq!(policy.id(), EpochRetentionPolicyId::APPEND_ONLY_LEDGER);
    assert_eq!(policy.enforcement(), EnforcementClass::Refuses);
    assert_eq!(policy.strength(), RetentionStrength::Ledgered);
    assert_eq!(
        policy.does_not_protect_against(),
        &[
            RetentionGap::RecordLoss,
            RetentionGap::HolderMisreporting,
            RetentionGap::WholeChainRewrite,
        ]
    );

    let stored = doc(
        vec![],
        vec![VerificationMethod::ed25519(
            VerificationMethodId::from_bytes([1; 16]),
            [0x11; 32],
            CustodyPosture::Software,
        )],
    );
    let incoming = doc(vec![], vec![derived_method(2, 7)]);
    let retained = [4u64, 7];
    let input = EpochAdmissionInput {
        stored: Some(&stored),
        incoming: &incoming,
        retained_epochs: &retained,
    };

    assert_eq!(
        policy.admit(&input),
        Err(EpochRetentionError::EpochReused { epoch: 7 })
    );

    // The same input separates the ledger from the other two media and from
    // the outcome modifier.
    assert_eq!(MethodSetOnly.admit(&input), Ok(EpochAdmission::Admitted));
    assert_eq!(
        DocumentHighWater.admit(&input),
        Ok(EpochAdmission::Admitted)
    );
    let wrapped = MarkAndReport::new(Arc::new(AppendOnlyLedger));
    assert_eq!(wrapped.strength(), RetentionStrength::Ledgered);
    assert_eq!(
        wrapped.admit(&input),
        Ok(EpochAdmission::AdmittedWithMark {
            mark: RetentionMark {
                epoch: 7,
                gap: RetentionGap::EvictedEpochReuse,
            },
        })
    );
}

/// TV-0984-4 — `MARK_AND_REPORT` (`0x0004`).
///
/// Stored state: high-water `"envelope-sign" = 9`; incoming: high-water
/// lowered to 5 (the TV-0984-2 input). Wrapping `DOCUMENT_HIGH_WATER` never
/// refuses the evaluated write: the inner `EpochEvicted { epoch: 9 }` becomes
/// `AdmittedWithMark` with epoch 9 and gap `RecordLoss`, while the wrapper's
/// strength remains the wrapped medium's `Marked` and its declared gaps are the
/// fixed union of every canonical medium's gaps. A wrapping of
/// `APPEND_ONLY_LEDGER` on the TV-0984-3 input yields an `EvictedEpochReuse`
/// mark at epoch 7 and delegates strength `Ledgered`.
#[test]
fn tv_0984_4_mark_and_report_vector() {
    let wrapped = MarkAndReport::new(Arc::new(DocumentHighWater));
    assert_eq!(wrapped.id(), EpochRetentionPolicyId::MARK_AND_REPORT);
    assert_eq!(wrapped.enforcement(), EnforcementClass::ReportsOnly);
    assert_eq!(wrapped.strength(), RetentionStrength::Marked);
    assert_eq!(
        wrapped.does_not_protect_against(),
        &[
            RetentionGap::EvictedEpochReuse,
            RetentionGap::RecordLoss,
            RetentionGap::HolderMisreporting,
            RetentionGap::WholeChainRewrite,
        ]
    );

    let stored = doc(vec![high_water("envelope-sign", 9)], vec![]);
    let incoming = doc(vec![high_water("envelope-sign", 5)], vec![]);
    let input = EpochAdmissionInput {
        stored: Some(&stored),
        incoming: &incoming,
        retained_epochs: &[],
    };

    // The wrapped medium refuses; the wrapper marks and reports.
    assert_eq!(
        DocumentHighWater.admit(&input),
        Err(EpochRetentionError::EpochEvicted { epoch: 9 })
    );
    assert_eq!(
        wrapped.admit(&input),
        Ok(EpochAdmission::AdmittedWithMark {
            mark: RetentionMark {
                epoch: 9,
                gap: RetentionGap::RecordLoss,
            },
        })
    );

    // A ledger medium keeps its own strength and its refusal becomes the
    // `EvictedEpochReuse` mark.
    let wrapped_ledger = MarkAndReport::new(Arc::new(AppendOnlyLedger));
    assert_eq!(wrapped_ledger.enforcement(), EnforcementClass::ReportsOnly);
    assert_eq!(wrapped_ledger.strength(), RetentionStrength::Ledgered);
    let stored = doc(
        vec![],
        vec![VerificationMethod::ed25519(
            VerificationMethodId::from_bytes([1; 16]),
            [0x11; 32],
            CustodyPosture::Software,
        )],
    );
    let incoming = doc(vec![], vec![derived_method(2, 7)]);
    let retained = [4u64, 7];
    let input = EpochAdmissionInput {
        stored: Some(&stored),
        incoming: &incoming,
        retained_epochs: &retained,
    };
    assert_eq!(
        wrapped_ledger.admit(&input),
        Ok(EpochAdmission::AdmittedWithMark {
            mark: RetentionMark {
                epoch: 7,
                gap: RetentionGap::EvictedEpochReuse,
            },
        })
    );
}
