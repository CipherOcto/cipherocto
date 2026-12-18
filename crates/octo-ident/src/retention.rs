//! The epoch retention policy seam (RFC-0984).
//!
//! An identity retires key epochs as its operational keys rotate. RFC-0983's
//! write boundary can refuse a duplicate epoch (E1), a regression (E2) and a
//! resurrection (E3), but the epoch the stored document no longer holds (E4)
//! needs a record that outlives the method set. There is more than one such
//! record, and more than one honest outcome when reuse is detected, so this
//! module specifies the **seam** rather than picking one:
//!
//! - [`EpochRetentionPolicyId`] names a behaviour in an open registry
//!   (`0x0001..=0x0004` canonical, `0x0005..=0x00FF` reserved,
//!   `0x0100..=0xFFFF` extension).
//! - [`EpochRetentionPolicy`] is the behaviour: a pure admission decision,
//!   an enforcement class, a declared strength and a required gap declaration.
//! - [`EpochRetentionPolicyRegistry`] holds the policies a process can
//!   evaluate and enforces RFC-0984 §R4's three registration rules.
//! - Four canonical policies ship as a toolbox (§R3): [`MethodSetOnly`],
//!   [`DocumentHighWater`], [`AppendOnlyLedger`] and [`MarkAndReport`].
//! - [`BindingRegime`] is the closed, RFC-allocated set of ways a chain may
//!   choose its policy; [`EpochRetentionPolicyRegistry::resolve_for_document`]
//!   resolves the id under the regime and enforces the rules RFC-0984 §R4/R5
//!   place on the registry.
//! - The document-carried fields — [`RetentionSelection`] and
//!   [`RetentionHighWater`] — are declared here and carried by
//!   [`crate::DidDocument`] (RFC-0984 §R6).
//!
//! # Layer
//!
//! Layer B: pure types plus one `RwLock<BTreeMap<..>>` registry. No I/O, no
//! clock, no randomness. A policy's [`EpochRetentionPolicy::admit`] is a pure
//! function of its [`EpochAdmissionInput`].

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use octo_scope::ScopeId;
use thiserror::Error;

use crate::registry::DidDocument;

/// Which retention policy is in force (RFC-0984 §R1).
///
/// A `u16` newtype rather than an enum, following `octo-scope::ScopeKind`: the
/// canonical ids are named constants, `0x0005..=0x00FF` is reserved and
/// `0x0100..=0xFFFF` is the extension namespace. A new canonical id is an RFC
/// allocation; a new extension id is a third party's, constrained by
/// [`EpochRetentionPolicyRegistry::register`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct EpochRetentionPolicyId(pub u16);

impl EpochRetentionPolicyId {
    /// The method set alone. Nothing outlives an eviction.
    pub const METHOD_SET_ONLY: Self = Self(0x0001);
    /// A per-purpose high-water mark on the document.
    pub const DOCUMENT_HIGH_WATER: Self = Self(0x0002);
    /// An append-only ledger outside the document.
    pub const APPEND_ONLY_LEDGER: Self = Self(0x0003);
    /// Marks, keeps and reports; never refuses an evaluated write.
    pub const MARK_AND_REPORT: Self = Self(0x0004);

    /// First allocated extension slot.
    pub const FIRST_EXTENSION: u16 = 0x0100;

    /// The wire value.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    /// Whether this is one of the four canonical ids (`0x0001..=0x0004`).
    #[must_use]
    pub const fn is_canonical(self) -> bool {
        self.0 >= 0x0001 && self.0 <= 0x0004
    }

    /// Whether this is in the extension namespace (`0x0100..=0xFFFF`).
    #[must_use]
    pub const fn is_extension(self) -> bool {
        self.0 >= Self::FIRST_EXTENSION
    }

    /// Whether this is in the reserved range — neither canonical nor
    /// extension (`0x0000` and `0x0005..=0x00FF`). A reserved id is not a
    /// valid extension and the registry refuses it.
    #[must_use]
    pub const fn is_reserved(self) -> bool {
        !self.is_canonical() && !self.is_extension()
    }
}

impl core::fmt::Display for EpochRetentionPolicyId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}

/// The closed set of binding regimes, as RFC-0984 allocates them.
///
/// `#[repr(u8)]` with explicit 1-based discriminants, because RFC-0985
/// §C4.1.3 pins these values as the DCS enum tags inside the amendment-context
/// preimage. A third party ships policies, not regimes; a new regime is an RFC
/// amendment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize),
    borsh(use_discriminant = true)
)]
pub enum BindingRegime {
    /// The chain names one policy. No per-document choice.
    ChainFixed = 1,
    /// The document names the policy. The id is in the signed body.
    DocumentNamed = 2,
    /// The document names a scope; governance maps scope to policy.
    ScopeMapped = 3,
}

/// How much reuse a policy can detect (RFC-0984 §R2).
///
/// The discriminants are in **increasing strength**, so the derived `Ord` is
/// the strength order and nothing else. This is the comparator RFC-0984 §R5
/// and RFC-0985 §C1.2/§C6.1/§C9 refusals use; it is never the derived `Ord`
/// over [`EpochRetentionPolicyId`], which is design order, not strength order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RetentionStrength {
    /// Nothing outlives an eviction. A reused epoch is indistinguishable from a
    /// fresh one.
    Unretained = 0,
    /// A bound carried on the document that refuses a reuse it can see, and
    /// detects nothing once the bound itself is evicted.
    Marked = 1,
    /// A record outside the document, so a reuse is detectable for as long as
    /// the record survives.
    Ledgered = 2,
}

/// The canonical `RetentionStrength` of a canonical id (RFC-0984 §R3, RFC-0985
/// §C9.1.1), or `None` for an id with no canonical strength.
///
/// The four canonical ids each have a value in §R3's table. `MARK_AND_REPORT`
/// delegates its strength to the medium it wraps; its value here is the
/// strength of the canonical wrapping the registry ships — `Marked`, from
/// [`DocumentHighWater`] (see [`EpochRetentionPolicyRegistry::new`]). This
/// helper is pure over the id so RFC-0985's configuration validation
/// (`ChainParams::validate`, `MissionParams::validate_against`) can compare
/// canonical strengths without a live policy registry.
#[must_use]
pub fn canonical_strength(id: EpochRetentionPolicyId) -> Option<RetentionStrength> {
    match id {
        EpochRetentionPolicyId::METHOD_SET_ONLY => Some(RetentionStrength::Unretained),
        EpochRetentionPolicyId::DOCUMENT_HIGH_WATER => Some(RetentionStrength::Marked),
        EpochRetentionPolicyId::APPEND_ONLY_LEDGER => Some(RetentionStrength::Ledgered),
        EpochRetentionPolicyId::MARK_AND_REPORT => Some(RetentionStrength::Marked),
        _ => None,
    }
}

/// What this policy can do to a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnforcementClass {
    /// This policy can refuse an evaluated write.
    Refuses,
    /// This policy never refuses a write it can evaluate; it marks, keeps and
    /// reports. An input it cannot evaluate is still
    /// `Err(EpochRetentionError::Indeterminate)`.
    ReportsOnly,
}

/// What a policy does NOT protect against (RFC-0984 §R2).
///
/// A required declaration, not an optional note. The DCS tag mapping of the
/// variants is fixed by RFC-0984 §R6 in declaration order:
/// `EvictedEpochReuse = 1`, `RecordLoss = 2`, `HolderMisreporting = 3`,
/// `WholeChainRewrite = 4`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize),
    borsh(use_discriminant = true)
)]
pub enum RetentionGap {
    /// Reuse of an epoch the retained record no longer holds (DCS tag 1).
    EvictedEpochReuse = 1,
    /// Loss of the retained record itself — a storage reset (DCS tag 2).
    RecordLoss = 2,
    /// A holder that under-declares its own epoch history (DCS tag 3).
    HolderMisreporting = 3,
    /// A whole chain rewritten and re-signed from genesis (DCS tag 4).
    WholeChainRewrite = 4,
}

/// Everything a policy may read. A policy MUST NOT read anything else
/// (RFC-0984 §R2).
pub struct EpochAdmissionInput<'a> {
    /// The document currently stored, or `None` for a first write.
    pub stored: Option<&'a DidDocument>,
    /// The document the write would store.
    pub incoming: &'a DidDocument,
    /// The epochs already retained for this identity, supplied by the storage
    /// boundary from RFC-0985 §C7's per-identity retention ledger. Empty when
    /// no ledger holds a record for this identity, and empty for every policy
    /// whose medium is not a ledger.
    pub retained_epochs: &'a [u64],
}

impl core::fmt::Debug for EpochAdmissionInput<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EpochAdmissionInput")
            .field("stored", &self.stored.is_some())
            .field("incoming", &self.incoming)
            .field("retained_epochs", &self.retained_epochs)
            .finish()
    }
}

/// A fact a `ReportsOnly` policy records without refusing the write
/// (RFC-0984 §R2). Carried in a [`RetentionMarkRecord`] stored beside the
/// document row, outside the signed body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct RetentionMark {
    /// The epoch the mark is about.
    pub epoch: u64,
    /// Which gap the mark witnesses.
    pub gap: RetentionGap,
}

/// What a policy decided. A refusal is `Err`, never a variant of this
/// (RFC-0984 §R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EpochAdmission {
    /// The write may land, unchanged.
    Admitted,
    /// The write may land, and the boundary MUST persist the given mark in a
    /// [`RetentionMarkRecord`].
    AdmittedWithMark {
        /// The mark to record against the write.
        mark: RetentionMark,
    },
}

/// Why a policy refused. Each variant names the rule it enforces
/// (RFC-0984 §R2).
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EpochRetentionError {
    /// The incoming document reuses an epoch the record holds.
    #[error("incoming document reuses retained epoch {epoch}")]
    EpochReused {
        /// The reused epoch.
        epoch: u64,
    },
    /// The incoming document evicts an epoch the policy must retain.
    #[error("incoming document evicts retained epoch {epoch}")]
    EpochEvicted {
        /// The evicted epoch.
        epoch: u64,
    },
    /// The incoming document is below the policy's declared strength floor.
    #[error("retention policy is below the declared strength floor")]
    StrengthBelowFloor,
    /// The policy cannot evaluate its input and refuses rather than guessing.
    #[error("retention policy cannot evaluate its input: {reason}")]
    Indeterminate {
        /// The reason the input is undecidable.
        reason: &'static str,
    },
}

/// The retention policy seam (RFC-0984 §R2).
pub trait EpochRetentionPolicy: Send + Sync {
    /// The id this policy answers to.
    fn id(&self) -> EpochRetentionPolicyId;

    /// How much reuse this policy can detect, as an explicit declaration.
    ///
    /// Required, and **not** derivable from `id()`: the ids are allocated in
    /// design order, not strength order.
    fn strength(&self) -> RetentionStrength;

    /// Decide whether this write may land, or refuse with a reason.
    ///
    /// A `Refuses` policy MUST return `Err` for a write it detects as reusing
    /// a retained epoch or evicting an epoch it must retain. A `ReportsOnly`
    /// policy never refuses an evaluated write: a detected reuse or eviction
    /// is returned as [`EpochAdmission::AdmittedWithMark`], never silently as
    /// [`EpochAdmission::Admitted`]. An input that cannot decide is
    /// `Err(EpochRetentionError::Indeterminate)` for both classes.
    fn admit(&self, input: &EpochAdmissionInput<'_>)
        -> Result<EpochAdmission, EpochRetentionError>;

    /// What this policy can do to a write.
    fn enforcement(&self) -> EnforcementClass;

    /// What this policy does NOT protect against.
    ///
    /// The slice MUST be a precomputed table: an implementation MUST NOT build
    /// it at call time, and MUST NOT return a declaration that varies with a
    /// deployment property. One id carries one declaration.
    fn does_not_protect_against(&self) -> &'static [RetentionGap];
}

/// How the document names its retention policy. The regime decides which
/// variant is legal (RFC-0984 §R6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub enum RetentionSelection {
    /// The id the document names under [`BindingRegime::DocumentNamed`].
    Policy(EpochRetentionPolicyId),
    /// The scope the document names under [`BindingRegime::ScopeMapped`].
    Scope(ScopeId),
}

/// One purpose's high-water epoch on the document, for
/// `DOCUMENT_HIGH_WATER` (RFC-0984 §R6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct RetentionHighWater {
    /// The RFC-0979 purpose tag, e.g. `"envelope-sign"`.
    pub purpose: String,
    /// The highest epoch observed for this purpose.
    pub high_epoch: u64,
}

/// The storage boundary's record of a mark returned by
/// [`EpochAdmission::AdmittedWithMark`] (RFC-0984 §R6). Stored beside the
/// document row, outside the signed document: a mark is a report, not signed
/// state, so it cannot be injected after signing into `document_body`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct RetentionMarkRecord {
    /// The identity the mark is about, in the RFC-0010 canonical DID form.
    pub identity: String,
    /// The mark the policy returned.
    pub mark: RetentionMark,
}

/// Validate a document's `retention_high_water` vector (RFC-0984 §R6).
///
/// Entries MUST hold at most one per purpose and be strictly ascending by the
/// UTF-8 bytes of `purpose`. A vector that is unsorted or repeats a purpose is
/// refused with `EpochRetentionError::Indeterminate { reason: "high-water
/// malformed" }`.
///
/// # Errors
/// [`EpochRetentionError::Indeterminate`] when the vector is unsorted or has a
/// duplicate purpose.
pub fn validate_high_water(entries: &[RetentionHighWater]) -> Result<(), EpochRetentionError> {
    for pair in entries.windows(2) {
        if pair[0].purpose.as_bytes() >= pair[1].purpose.as_bytes() {
            return Err(EpochRetentionError::Indeterminate {
                reason: "high-water malformed",
            });
        }
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// Canonical policies (RFC-0984 §R3)
// -----------------------------------------------------------------------------

static METHOD_SET_ONLY_GAPS: &[RetentionGap] =
    &[RetentionGap::EvictedEpochReuse, RetentionGap::RecordLoss];
static DOCUMENT_HIGH_WATER_GAPS: &[RetentionGap] =
    &[RetentionGap::RecordLoss, RetentionGap::WholeChainRewrite];
static APPEND_ONLY_LEDGER_GAPS: &[RetentionGap] = &[
    RetentionGap::RecordLoss,
    RetentionGap::HolderMisreporting,
    RetentionGap::WholeChainRewrite,
];
static MARK_AND_REPORT_GAPS: &[RetentionGap] = &[
    RetentionGap::EvictedEpochReuse,
    RetentionGap::RecordLoss,
    RetentionGap::HolderMisreporting,
    RetentionGap::WholeChainRewrite,
];

/// The method-set-only policy (RFC-0984 §R3).
///
/// Today's behaviour, declared honestly: nothing outlives an eviction, so the
/// policy cannot detect a reuse and refuses no evaluated write. Its gaps are
/// [`RetentionGap::EvictedEpochReuse`] and [`RetentionGap::RecordLoss`].
#[derive(Clone, Copy, Debug, Default)]
pub struct MethodSetOnly;

impl EpochRetentionPolicy for MethodSetOnly {
    fn id(&self) -> EpochRetentionPolicyId {
        EpochRetentionPolicyId::METHOD_SET_ONLY
    }

    fn strength(&self) -> RetentionStrength {
        RetentionStrength::Unretained
    }

    fn admit(
        &self,
        _input: &EpochAdmissionInput<'_>,
    ) -> Result<EpochAdmission, EpochRetentionError> {
        // Nothing is retained, so there is no retention rule to fail.
        Ok(EpochAdmission::Admitted)
    }

    fn enforcement(&self) -> EnforcementClass {
        EnforcementClass::ReportsOnly
    }

    fn does_not_protect_against(&self) -> &'static [RetentionGap] {
        METHOD_SET_ONLY_GAPS
    }
}

/// The document high-water policy (RFC-0984 §R3).
///
/// The document carries a per-purpose `retention_high_water` mark in its signed
/// body. The policy validates the mark and refuses a write that lowers a stored
/// entry or an epoch stored derived methods imply, returning
/// `EpochRetentionError::EpochEvicted` / `Indeterminate`. It never mutates the
/// document: the incoming document is signed by its holder and the high-water
/// field is part of the signed body the holder sets.
#[derive(Clone, Copy, Debug, Default)]
pub struct DocumentHighWater;

impl EpochRetentionPolicy for DocumentHighWater {
    fn id(&self) -> EpochRetentionPolicyId {
        EpochRetentionPolicyId::DOCUMENT_HIGH_WATER
    }

    fn strength(&self) -> RetentionStrength {
        RetentionStrength::Marked
    }

    fn admit(
        &self,
        input: &EpochAdmissionInput<'_>,
    ) -> Result<EpochAdmission, EpochRetentionError> {
        if let Some(stored) = input.stored {
            validate_high_water(&stored.retention_high_water)?;
        }
        validate_high_water(&input.incoming.retention_high_water)?;

        // Every stored high-water entry must be retained or raised.
        if let Some(stored) = input.stored {
            for entry in &stored.retention_high_water {
                let retained = input.incoming.retention_high_water.iter().any(|candidate| {
                    candidate.purpose == entry.purpose && candidate.high_epoch >= entry.high_epoch
                });
                if !retained {
                    return Err(EpochRetentionError::EpochEvicted {
                        epoch: entry.high_epoch,
                    });
                }
            }
        }

        // An incoming high-water entry must cover every incoming derived method
        // for its purpose; otherwise the document contradicts itself.
        for entry in &input.incoming.retention_high_water {
            for method in &input.incoming.verification_methods {
                if let Some(provenance) = method.derivation {
                    if provenance.purpose.as_bytes() == entry.purpose.as_bytes()
                        && provenance.key_epoch > entry.high_epoch
                    {
                        return Err(EpochRetentionError::Indeterminate {
                            reason: "high-water malformed",
                        });
                    }
                }
            }
        }

        // A stored derived method's epoch must be retained by the incoming
        // high-water state, even when the stored vector had no entry for it.
        if let Some(stored) = input.stored {
            let mut max_by_purpose: BTreeMap<&[u8], u64> = BTreeMap::new();
            for method in &stored.verification_methods {
                if let Some(provenance) = method.derivation {
                    let purpose = provenance.purpose.as_bytes();
                    let entry = max_by_purpose.entry(purpose).or_insert(0);
                    if provenance.key_epoch > *entry {
                        *entry = provenance.key_epoch;
                    }
                }
            }
            for (purpose, max_epoch) in max_by_purpose {
                let retained = input.incoming.retention_high_water.iter().any(|candidate| {
                    candidate.purpose.as_bytes() == purpose && candidate.high_epoch >= max_epoch
                });
                if !retained {
                    return Err(EpochRetentionError::EpochEvicted { epoch: max_epoch });
                }
            }
        }

        Ok(EpochAdmission::Admitted)
    }

    fn enforcement(&self) -> EnforcementClass {
        EnforcementClass::Refuses
    }

    fn does_not_protect_against(&self) -> &'static [RetentionGap] {
        DOCUMENT_HIGH_WATER_GAPS
    }
}

/// The append-only ledger policy (RFC-0984 §R3).
///
/// The boundary supplies `retained_epochs`, read from RFC-0985 §C7's chained
/// per-identity retention ledger. A stored derived epoch may be evicted only
/// when the ledger retains it; an incoming derived epoch the ledger already
/// holds is a reuse and is refused.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppendOnlyLedger;

impl EpochRetentionPolicy for AppendOnlyLedger {
    fn id(&self) -> EpochRetentionPolicyId {
        EpochRetentionPolicyId::APPEND_ONLY_LEDGER
    }

    fn strength(&self) -> RetentionStrength {
        RetentionStrength::Ledgered
    }

    fn admit(
        &self,
        input: &EpochAdmissionInput<'_>,
    ) -> Result<EpochAdmission, EpochRetentionError> {
        for method in &input.incoming.verification_methods {
            if let Some(provenance) = method.derivation {
                if input.retained_epochs.contains(&provenance.key_epoch) {
                    return Err(EpochRetentionError::EpochReused {
                        epoch: provenance.key_epoch,
                    });
                }
            }
        }

        if let Some(stored) = input.stored {
            for method in &stored.verification_methods {
                if let Some(provenance) = method.derivation {
                    let epoch = provenance.key_epoch;
                    let still_present =
                        input.incoming.verification_methods.iter().any(|candidate| {
                            candidate
                                .derivation
                                .is_some_and(|other| other.key_epoch == epoch)
                        });
                    if !still_present && !input.retained_epochs.contains(&epoch) {
                        return Err(EpochRetentionError::EpochEvicted { epoch });
                    }
                }
            }
        }

        Ok(EpochAdmission::Admitted)
    }

    fn enforcement(&self) -> EnforcementClass {
        EnforcementClass::Refuses
    }

    fn does_not_protect_against(&self) -> &'static [RetentionGap] {
        APPEND_ONLY_LEDGER_GAPS
    }
}

/// The mark-and-report outcome modifier (RFC-0984 §R3).
///
/// Wraps another medium, adopts RFC-0976 Rule G7's mark-keep-report posture,
/// and never refuses an evaluated write. Its strength is the wrapped medium's
/// — a modifier cannot raise a floor by wrapping. Its declared gaps are the
/// static union of every canonical medium's gaps.
pub struct MarkAndReport {
    inner: Arc<dyn EpochRetentionPolicy>,
}

impl MarkAndReport {
    /// Wrap `inner` as the medium whose evaluated refusals are reported as
    /// marks rather than refused.
    #[must_use]
    pub fn new(inner: Arc<dyn EpochRetentionPolicy>) -> Self {
        Self { inner }
    }
}

impl EpochRetentionPolicy for MarkAndReport {
    fn id(&self) -> EpochRetentionPolicyId {
        EpochRetentionPolicyId::MARK_AND_REPORT
    }

    fn strength(&self) -> RetentionStrength {
        self.inner.strength()
    }

    fn admit(
        &self,
        input: &EpochAdmissionInput<'_>,
    ) -> Result<EpochAdmission, EpochRetentionError> {
        match self.inner.admit(input) {
            Ok(EpochAdmission::Admitted) => Ok(EpochAdmission::Admitted),
            Ok(EpochAdmission::AdmittedWithMark { mark }) => {
                Ok(EpochAdmission::AdmittedWithMark { mark })
            }
            Err(EpochRetentionError::EpochReused { epoch }) => {
                Ok(EpochAdmission::AdmittedWithMark {
                    mark: RetentionMark {
                        epoch,
                        gap: RetentionGap::EvictedEpochReuse,
                    },
                })
            }
            Err(EpochRetentionError::EpochEvicted { epoch }) => {
                Ok(EpochAdmission::AdmittedWithMark {
                    mark: RetentionMark {
                        epoch,
                        gap: RetentionGap::RecordLoss,
                    },
                })
            }
            Err(EpochRetentionError::Indeterminate { reason }) => {
                Err(EpochRetentionError::Indeterminate { reason })
            }
            Err(other) => Err(other),
        }
    }

    fn enforcement(&self) -> EnforcementClass {
        EnforcementClass::ReportsOnly
    }

    fn does_not_protect_against(&self) -> &'static [RetentionGap] {
        MARK_AND_REPORT_GAPS
    }
}

// -----------------------------------------------------------------------------
// Registry (RFC-0984 §R4)
// -----------------------------------------------------------------------------

/// Why registration or lookup refused. Each variant names the rule it
/// enforces (RFC-0984 §R4).
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RetentionRegistryError {
    /// Two behaviours under one id is an ambiguity, not a redundancy; refused
    /// even when the two policies are byte-identical.
    #[error("a retention policy is already registered under {id}")]
    DuplicatePolicy {
        /// The id already taken.
        id: EpochRetentionPolicyId,
    },
    /// An id in the reserved band is neither canonical nor a third-party
    /// extension slot.
    #[error("retention policy id {id} is reserved and cannot be registered")]
    ReservedPolicyId {
        /// The rejected id.
        id: EpochRetentionPolicyId,
    },
    /// An extension-range id that can refuse an agreed write.
    #[error("extension retention policy {id} cannot declare Refuses")]
    ExtensionCannotRefuse {
        /// The rejected id.
        id: EpochRetentionPolicyId,
    },
    /// The id is not registered.
    #[error("no retention policy is registered under {id}")]
    UnknownPolicy {
        /// The unknown id.
        id: EpochRetentionPolicyId,
    },
}

/// Why a document's policy selection refused (RFC-0984 §R4).
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RetentionSelectionError {
    /// The document names an id this registry does not hold.
    #[error("retention policy {id} is not registered")]
    UnknownPolicy {
        /// The unknown id.
        id: EpochRetentionPolicyId,
    },
    /// The write would move a document to a canonical policy of lower canonical
    /// strength than the canonical policy it replaces.
    #[error(
        "retention policy downgrade from {from} ({from_strength:?}) to {to} ({to_strength:?})"
    )]
    RetentionDowngrade {
        /// The policy being replaced.
        from: EpochRetentionPolicyId,
        /// The incoming policy.
        to: EpochRetentionPolicyId,
        /// The canonical strength of `from`.
        from_strength: RetentionStrength,
        /// The canonical strength of `to`.
        to_strength: RetentionStrength,
    },
    /// The range of policies a document may select resolved to an
    /// extension-range id.
    #[error("extension retention policy {policy} is not selectable")]
    ExtensionPolicyNotSelectable {
        /// The offending extension id.
        policy: EpochRetentionPolicyId,
    },
    /// The caller supplied a policy id that is not the id the document carries.
    #[error("supplied policy {supplied} does not match document policy {document}")]
    PolicyIdMismatch {
        /// The id supplied by the caller.
        supplied: EpochRetentionPolicyId,
        /// The id the document carries.
        document: EpochRetentionPolicyId,
    },
    /// A document's `retention_selection` is missing or has the wrong shape for
    /// its regime.
    #[error("document retention selection is missing or has the wrong shape for its regime")]
    InvalidSelection,
    /// The incoming document's resolved policy has lower canonical strength
    /// than the chain floor.
    #[error(
        "retention policy {policy} ({policy_strength:?}) is below chain floor {floor} ({floor_strength:?})"
    )]
    BelowChainFloor {
        /// The incoming resolved policy.
        policy: EpochRetentionPolicyId,
        /// The chain floor policy.
        floor: EpochRetentionPolicyId,
        /// The incoming policy's canonical strength.
        policy_strength: RetentionStrength,
        /// The floor policy's canonical strength.
        floor_strength: RetentionStrength,
    },
    /// Under `ScopeMapped`, a document's scope is absent from the active
    /// scope-to-policy mapping (RFC-0984 §R5, RFC-0985 §C10.4).
    ///
    /// Allocated by RFC-0984 §R4's `RetentionSelectionError` enumeration;
    /// §Error Handling names the boundary as the enforcement point on every
    /// write, including a first write. The absence is reported as itself
    /// rather than folded into `InvalidSelection` (which describes the
    /// document's selection shape) or `UnknownPolicy` (which names a policy id
    /// the document did not carry).
    #[error("retention scope {scope:?} is not mapped to a policy in the active chain params")]
    ScopeNotMapped {
        /// The scope absent from the active mapping.
        scope: ScopeId,
    },
}

/// The registry of retention policies (RFC-0984 §R4).
///
/// `RwLock<BTreeMap<..>>` so registration is ordered and an id lookup is
/// deterministic. The registry holds the policy map and nothing else: no chain
/// configuration and no scope-to-policy mapping.
pub struct EpochRetentionPolicyRegistry {
    inner: RwLock<BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>>,
}

impl core::fmt::Debug for EpochRetentionPolicyRegistry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let ids: Vec<EpochRetentionPolicyId> = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .keys()
            .copied()
            .collect();
        f.debug_struct("EpochRetentionPolicyRegistry")
            .field("policies", &ids)
            .finish()
    }
}

impl EpochRetentionPolicyRegistry {
    /// A registry holding no policies.
    ///
    /// [`Self::new`] is the ordinary constructor and ships the four canonical
    /// policies; `empty` exists so the registration rules can be exercised
    /// against an unoccupied id space and for callers assembling a custom set.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            inner: RwLock::new(BTreeMap::new()),
        }
    }

    /// A registry holding the four canonical policies (RFC-0984 §R3).
    ///
    /// The canonical `MARK_AND_REPORT` wraps [`DocumentHighWater`], so its
    /// delegated strength is `Marked`. Shipping these is a toolbox, not a
    /// binding: a chain binds a regime and policy at genesis (RFC-0985).
    #[must_use]
    pub fn new() -> Self {
        let registry = Self::empty();
        registry
            .register(Arc::new(MethodSetOnly))
            .expect("built-in METHOD_SET_ONLY registers");
        registry
            .register(Arc::new(DocumentHighWater))
            .expect("built-in DOCUMENT_HIGH_WATER registers");
        registry
            .register(Arc::new(AppendOnlyLedger))
            .expect("built-in APPEND_ONLY_LEDGER registers");
        registry
            .register(Arc::new(MarkAndReport::new(Arc::new(DocumentHighWater))))
            .expect("built-in MARK_AND_REPORT registers");
        registry
    }

    /// Register a policy, enforcing RFC-0984 §R4's three refusals.
    ///
    /// # Errors
    /// - [`RetentionRegistryError::ReservedPolicyId`] for an id in the reserved
    ///   band (`0x0000` and `0x0005..=0x00FF`).
    /// - [`RetentionRegistryError::ExtensionCannotRefuse`] for an
    ///   extension-range id declaring [`EnforcementClass::Refuses`].
    /// - [`RetentionRegistryError::DuplicatePolicy`] when the id is already
    ///   taken — even by a byte-identical policy.
    pub fn register(
        &self,
        policy: Arc<dyn EpochRetentionPolicy>,
    ) -> Result<(), RetentionRegistryError> {
        let id = policy.id();
        if id.is_reserved() {
            return Err(RetentionRegistryError::ReservedPolicyId { id });
        }
        if id.is_extension() && policy.enforcement() == EnforcementClass::Refuses {
            return Err(RetentionRegistryError::ExtensionCannotRefuse { id });
        }
        let mut guard = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.contains_key(&id) {
            return Err(RetentionRegistryError::DuplicatePolicy { id });
        }
        guard.insert(id, policy);
        Ok(())
    }

    /// Resolve an id to its policy.
    ///
    /// # Errors
    /// [`RetentionRegistryError::UnknownPolicy`] when this registry does not
    /// hold `id`.
    pub fn get(
        &self,
        id: EpochRetentionPolicyId,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionRegistryError> {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&id)
            .cloned()
            .ok_or(RetentionRegistryError::UnknownPolicy { id })
    }

    /// Resolve the policy a document names, enforcing the selection shape, the
    /// document-named binding, the extension refusal and — under
    /// `DocumentNamed` — the chain floor and canonical downgrade (RFC-0984
    /// §R4, §R5).
    ///
    /// # Regime rules
    ///
    /// - **Shape, every regime.** `ChainFixed` requires `retention_selection =
    ///   None` on both documents; `DocumentNamed` requires
    ///   `Some(RetentionSelection::Policy(_))` on the incoming document and on
    ///   the stored document when present; `ScopeMapped` requires
    ///   `Some(RetentionSelection::Scope(_))` on both. A mismatch is
    ///   [`RetentionSelectionError::InvalidSelection`].
    /// - **`ChainFixed`.** The incoming id is resolved; the floor and downgrade
    ///   comparisons are vacuous by construction (both ids are the chain's), so
    ///   this method never refuses them.
    /// - **`DocumentNamed`.** The supplied `incoming_policy_id` MUST equal the
    ///   incoming document's `Policy(id)`, and a supplied `stored_policy_id`
    ///   MUST equal the stored document's `Policy(id)`, else
    ///   [`RetentionSelectionError::PolicyIdMismatch`]. An extension-range
    ///   incoming id is refused with
    ///   [`RetentionSelectionError::ExtensionPolicyNotSelectable`] on every
    ///   write, whether or not a stored predecessor exists. The id is resolved
    ///   (else `UnknownPolicy`). If `chain_floor_policy_id` is `Some`, the
    ///   incoming policy's [`RetentionStrength`] is compared with the floor's
    ///   and a lower strength refuses with `BelowChainFloor` — on a first write
    ///   too. If `stored_policy_id` is `Some`, moving from a canonical stored
    ///   policy to a canonical incoming policy of lower strength refuses with
    ///   `RetentionDowngrade`; moving from an extension-range stored id to a
    ///   canonical one is always permitted (RFC-0985 §C9.3), and an extension
    ///   stored id is not resolved for the downgrade check.
    /// - **`ScopeMapped`.** This method checks the selection shape and resolves
    ///   `incoming_policy_id` only. It does **not** enforce the chain floor,
    ///   the downgrade comparison or the extension refusal: the document names
    ///   a scope rather than an id, so the storage boundary resolves both
    ///   scopes through RFC-0985 §C10.4's active mapping and enforces those
    ///   rules with [`enforce_scope_mapped_selection`]. A successful return
    ///   here is not evidence that the floor was checked.
    ///
    /// # Errors
    /// [`RetentionSelectionError`] naming the rule that refused.
    pub fn resolve_for_document(
        &self,
        regime: BindingRegime,
        stored: Option<&DidDocument>,
        incoming: &DidDocument,
        stored_policy_id: Option<EpochRetentionPolicyId>,
        incoming_policy_id: EpochRetentionPolicyId,
        chain_floor_policy_id: Option<EpochRetentionPolicyId>,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError> {
        // The registry's method takes the snapshot of its contents at the call
        // and delegates to the snapshot method below, so there is one copy of
        // the resolution logic and no second read of the live registry
        // afterwards (RFC-0985 §Determinism 1).
        EpochRetentionPolicySnapshot::of(self).resolve_for_document(
            regime,
            stored,
            incoming,
            stored_policy_id,
            incoming_policy_id,
            chain_floor_policy_id,
        )
    }
}

impl Default for EpochRetentionPolicyRegistry {
    fn default() -> Self {
        Self::new()
    }
}

fn check_selection_shape(
    regime: BindingRegime,
    stored: Option<&DidDocument>,
    incoming: &DidDocument,
) -> Result<(), RetentionSelectionError> {
    let incoming_selection = incoming.retention_selection.as_ref();
    let stored_selection = stored.and_then(|document| document.retention_selection.as_ref());
    let matches = match regime {
        BindingRegime::ChainFixed => incoming_selection.is_none() && stored_selection.is_none(),
        BindingRegime::DocumentNamed => {
            matches!(incoming_selection, Some(RetentionSelection::Policy(_)))
                && (stored.is_none()
                    || matches!(stored_selection, Some(RetentionSelection::Policy(_))))
        }
        BindingRegime::ScopeMapped => {
            matches!(incoming_selection, Some(RetentionSelection::Scope(_)))
                && (stored.is_none()
                    || matches!(stored_selection, Some(RetentionSelection::Scope(_))))
        }
    };
    if matches {
        Ok(())
    } else {
        Err(RetentionSelectionError::InvalidSelection)
    }
}

/// The policy id a document's selection names, if it carries
/// `RetentionSelection::Policy`. Shared with the write-boundary helper.
pub(crate) fn selection_policy_id(document: &DidDocument) -> Option<EpochRetentionPolicyId> {
    match document.retention_selection {
        Some(RetentionSelection::Policy(id)) => Some(id),
        _ => None,
    }
}

/// The scope a document's selection names, if it carries
/// `RetentionSelection::Scope`. Shared with the write-boundary helper.
pub(crate) fn selection_scope(document: &DidDocument) -> Option<ScopeId> {
    match document.retention_selection {
        Some(RetentionSelection::Scope(scope)) => Some(scope),
        _ => None,
    }
}

/// Enforce RFC-0984 §R5 and RFC-0985 §C9.2/§C9.3 under
/// [`BindingRegime::ScopeMapped`].
///
/// The document names a scope rather than a policy id, so the storage boundary
/// resolves both the stored document's scope and the incoming document's scope
/// through RFC-0985 §C10.4's active `retention_scope_policy` mapping and passes
/// the two resolved ids here. This helper:
///
/// - refuses an extension-range `incoming_policy_id` with
///   [`RetentionSelectionError::ExtensionPolicyNotSelectable`] on every write;
/// - resolves the incoming policy (else `UnknownPolicy`);
/// - compares its [`RetentionStrength`] with `chain_floor_policy_id` when
///   supplied, refusing a lower strength with `BelowChainFloor`;
/// - compares it with `stored_policy_id` when supplied, refusing a lower
///   strength with `RetentionDowngrade` — except that moving from an
///   extension-range stored id to a canonical incoming one is always permitted
///   (RFC-0985 §C9.3) and the extension stored id need not be resolvable.
///
/// The comparator is always [`RetentionStrength`], never the id's `Ord`.
///
/// # Errors
/// [`RetentionSelectionError`] naming the rule that refused.
pub fn enforce_scope_mapped_selection(
    registry: &EpochRetentionPolicyRegistry,
    stored_policy_id: Option<EpochRetentionPolicyId>,
    incoming_policy_id: EpochRetentionPolicyId,
    chain_floor_policy_id: Option<EpochRetentionPolicyId>,
) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError> {
    EpochRetentionPolicySnapshot::of(registry).enforce_scope_mapped_selection(
        stored_policy_id,
        incoming_policy_id,
        chain_floor_policy_id,
    )
}

/// A frozen view of a registry's contents at one instant (RFC-0984 §R4).
///
/// `ChainParams::validate` (RFC-0985 §C1.2) reads policy ids and strengths
/// through this snapshot rather than through the live registry, so validation
/// is a pure function of its inputs.
#[derive(Clone)]
pub struct EpochRetentionPolicySnapshot {
    policies: BTreeMap<EpochRetentionPolicyId, Arc<dyn EpochRetentionPolicy>>,
}

impl EpochRetentionPolicySnapshot {
    /// Take a snapshot of the policies the registry holds now.
    #[must_use]
    pub fn of(registry: &EpochRetentionPolicyRegistry) -> Self {
        let policies = registry
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        Self { policies }
    }

    /// Resolve an id to the policy the snapshot froze, or `None`.
    #[must_use]
    pub fn get(&self, id: EpochRetentionPolicyId) -> Option<Arc<dyn EpochRetentionPolicy>> {
        self.policies.get(&id).cloned()
    }

    fn require(
        &self,
        id: EpochRetentionPolicyId,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError> {
        self.get(id)
            .ok_or(RetentionSelectionError::UnknownPolicy { id })
    }

    /// Snapshot-backed form of
    /// [`EpochRetentionPolicyRegistry::resolve_for_document`] (RFC-0984 §R4,
    /// §R5).
    ///
    /// Identical resolution rules, read only from the frozen snapshot taken at
    /// the call so validation never consults the live registry afterwards
    /// (RFC-0985 §Determinism 1).
    ///
    /// # Errors
    /// [`RetentionSelectionError`] naming the rule that refused.
    pub fn resolve_for_document(
        &self,
        regime: BindingRegime,
        stored: Option<&DidDocument>,
        incoming: &DidDocument,
        stored_policy_id: Option<EpochRetentionPolicyId>,
        incoming_policy_id: EpochRetentionPolicyId,
        chain_floor_policy_id: Option<EpochRetentionPolicyId>,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError> {
        check_selection_shape(regime, stored, incoming)?;

        match regime {
            BindingRegime::ChainFixed => self.require(incoming_policy_id),
            BindingRegime::DocumentNamed => {
                let document_id = selection_policy_id(incoming);
                let document_id = match document_id {
                    Some(id) => id,
                    None => return Err(RetentionSelectionError::InvalidSelection),
                };
                if incoming_policy_id != document_id {
                    return Err(RetentionSelectionError::PolicyIdMismatch {
                        supplied: incoming_policy_id,
                        document: document_id,
                    });
                }
                if let Some(stored_doc) = stored {
                    let stored_document_id = match selection_policy_id(stored_doc) {
                        Some(id) => id,
                        None => return Err(RetentionSelectionError::InvalidSelection),
                    };
                    if let Some(supplied_stored) = stored_policy_id {
                        if supplied_stored != stored_document_id {
                            return Err(RetentionSelectionError::PolicyIdMismatch {
                                supplied: supplied_stored,
                                document: stored_document_id,
                            });
                        }
                    }
                }
                if incoming_policy_id.is_extension() {
                    return Err(RetentionSelectionError::ExtensionPolicyNotSelectable {
                        policy: incoming_policy_id,
                    });
                }
                let incoming_policy = self.require(incoming_policy_id)?;

                if let Some(floor_id) = chain_floor_policy_id {
                    let floor_policy = self.require(floor_id)?;
                    let policy_strength = incoming_policy.strength();
                    let floor_strength = floor_policy.strength();
                    if policy_strength < floor_strength {
                        return Err(RetentionSelectionError::BelowChainFloor {
                            policy: incoming_policy_id,
                            floor: floor_id,
                            policy_strength,
                            floor_strength,
                        });
                    }
                }

                if let Some(stored_id) = stored_policy_id {
                    if !stored_id.is_extension() {
                        let stored_policy = self.require(stored_id)?;
                        let from_strength = stored_policy.strength();
                        let to_strength = incoming_policy.strength();
                        if to_strength < from_strength {
                            return Err(RetentionSelectionError::RetentionDowngrade {
                                from: stored_id,
                                to: incoming_policy_id,
                                from_strength,
                                to_strength,
                            });
                        }
                    }
                }

                Ok(incoming_policy)
            }
            BindingRegime::ScopeMapped => self.require(incoming_policy_id),
        }
    }

    /// Snapshot-backed form of [`enforce_scope_mapped_selection`] (RFC-0984
    /// §R5, RFC-0985 §C9.2/§C9.3).
    ///
    /// # Errors
    /// [`RetentionSelectionError`] naming the rule that refused.
    pub fn enforce_scope_mapped_selection(
        &self,
        stored_policy_id: Option<EpochRetentionPolicyId>,
        incoming_policy_id: EpochRetentionPolicyId,
        chain_floor_policy_id: Option<EpochRetentionPolicyId>,
    ) -> Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError> {
        if incoming_policy_id.is_extension() {
            return Err(RetentionSelectionError::ExtensionPolicyNotSelectable {
                policy: incoming_policy_id,
            });
        }
        let incoming_policy = self.require(incoming_policy_id)?;

        if let Some(floor_id) = chain_floor_policy_id {
            let floor_policy = self.require(floor_id)?;
            let policy_strength = incoming_policy.strength();
            let floor_strength = floor_policy.strength();
            if policy_strength < floor_strength {
                return Err(RetentionSelectionError::BelowChainFloor {
                    policy: incoming_policy_id,
                    floor: floor_id,
                    policy_strength,
                    floor_strength,
                });
            }
        }

        if let Some(stored_id) = stored_policy_id {
            if !stored_id.is_extension() {
                let stored_policy = self.require(stored_id)?;
                let from_strength = stored_policy.strength();
                let to_strength = incoming_policy.strength();
                if to_strength < from_strength {
                    return Err(RetentionSelectionError::RetentionDowngrade {
                        from: stored_id,
                        to: incoming_policy_id,
                        from_strength,
                        to_strength,
                    });
                }
            }
        }

        Ok(incoming_policy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operational_key::OperationalPurpose;
    use crate::rich_document::{CustodyPosture, VerificationMethod};
    use crate::signature_algorithm::{AlgorithmId, VerificationMethodId};
    use octo_scope::ScopeKind;

    fn method(id: u8, purpose: OperationalPurpose, epoch: u64) -> VerificationMethod {
        VerificationMethod::derived(
            VerificationMethodId::from_bytes([id; 16]),
            AlgorithmId::derive("ed25519"),
            vec![id; 32],
            purpose,
            epoch,
            CustodyPosture::Software,
        )
    }

    fn doc(
        selection: Option<RetentionSelection>,
        high_water: Vec<RetentionHighWater>,
        methods: Vec<VerificationMethod>,
    ) -> DidDocument {
        DidDocument {
            public_key: [0xAA; 32],
            revoked: false,
            verification_methods: methods,
            retention_selection: selection,
            retention_high_water: high_water,
            ..Default::default()
        }
    }

    fn policy_selection(id: EpochRetentionPolicyId) -> Option<RetentionSelection> {
        Some(RetentionSelection::Policy(id))
    }

    fn scope_selection() -> Option<RetentionSelection> {
        Some(RetentionSelection::Scope(ScopeId::new(
            ScopeKind::IDENTITY,
            [0x11; 32],
        )))
    }

    fn high_water(purpose: &str, high_epoch: u64) -> RetentionHighWater {
        RetentionHighWater {
            purpose: purpose.to_owned(),
            high_epoch,
        }
    }

    struct StubPolicy {
        id: EpochRetentionPolicyId,
        enforcement: EnforcementClass,
        strength: RetentionStrength,
        gaps: &'static [RetentionGap],
    }

    impl EpochRetentionPolicy for StubPolicy {
        fn id(&self) -> EpochRetentionPolicyId {
            self.id
        }

        fn strength(&self) -> RetentionStrength {
            self.strength
        }

        fn admit(
            &self,
            _input: &EpochAdmissionInput<'_>,
        ) -> Result<EpochAdmission, EpochRetentionError> {
            Ok(EpochAdmission::Admitted)
        }

        fn enforcement(&self) -> EnforcementClass {
            self.enforcement
        }

        fn does_not_protect_against(&self) -> &'static [RetentionGap] {
            self.gaps
        }
    }

    fn stub(id: u16, enforcement: EnforcementClass) -> Arc<dyn EpochRetentionPolicy> {
        Arc::new(StubPolicy {
            id: EpochRetentionPolicyId(id),
            enforcement,
            strength: RetentionStrength::Unretained,
            gaps: &[],
        })
    }

    fn selection_err(
        result: Result<Arc<dyn EpochRetentionPolicy>, RetentionSelectionError>,
    ) -> RetentionSelectionError {
        match result {
            Ok(policy) => panic!("expected selection error, got policy {}", policy.id()),
            Err(error) => error,
        }
    }

    // ---------------------------------------------------------------------
    // R1 — the id and its band predicates
    // ---------------------------------------------------------------------

    #[test]
    fn band_predicates_classify_ids() {
        assert_eq!(EpochRetentionPolicyId::METHOD_SET_ONLY.0, 0x0001);
        assert_eq!(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER.0, 0x0002);
        assert_eq!(EpochRetentionPolicyId::APPEND_ONLY_LEDGER.0, 0x0003);
        assert_eq!(EpochRetentionPolicyId::MARK_AND_REPORT.0, 0x0004);
        assert_eq!(EpochRetentionPolicyId::FIRST_EXTENSION, 0x0100);

        for value in [0x0001u16, 0x0002, 0x0003, 0x0004] {
            let id = EpochRetentionPolicyId(value);
            assert!(id.is_canonical(), "{value:#06x} is canonical");
            assert!(!id.is_reserved());
            assert!(!id.is_extension());
        }
        for value in [0x0005u16, 0x0010, 0x00FF] {
            let id = EpochRetentionPolicyId(value);
            assert!(!id.is_canonical());
            assert!(id.is_reserved(), "{value:#06x} is reserved");
            assert!(!id.is_extension());
        }
        assert!(EpochRetentionPolicyId(0x0000).is_reserved());
        for value in [0x0100u16, 0x0200, 0xFFFF] {
            let id = EpochRetentionPolicyId(value);
            assert!(!id.is_canonical());
            assert!(!id.is_reserved());
            assert!(id.is_extension(), "{value:#06x} is extension");
        }
    }

    // ---------------------------------------------------------------------
    // R4 — the registration truth table
    // ---------------------------------------------------------------------

    #[test]
    fn registration_truth_table() {
        // canonical + Refuses -> accepted
        let registry = EpochRetentionPolicyRegistry::empty();
        assert_eq!(
            registry.register(stub(0x0001, EnforcementClass::Refuses)),
            Ok(())
        );
        // canonical + ReportsOnly -> accepted
        let registry = EpochRetentionPolicyRegistry::empty();
        assert_eq!(
            registry.register(stub(0x0002, EnforcementClass::ReportsOnly)),
            Ok(())
        );
        // reserved + ReportsOnly -> refused
        let registry = EpochRetentionPolicyRegistry::empty();
        for enforcement in [EnforcementClass::ReportsOnly, EnforcementClass::Refuses] {
            assert_eq!(
                registry.register(stub(0x0005, enforcement)),
                Err(RetentionRegistryError::ReservedPolicyId {
                    id: EpochRetentionPolicyId(0x0005)
                })
            );
            assert_eq!(
                registry.register(stub(0x00FF, enforcement)),
                Err(RetentionRegistryError::ReservedPolicyId {
                    id: EpochRetentionPolicyId(0x00FF)
                })
            );
        }
        assert_eq!(
            registry.register(stub(0x0000, EnforcementClass::ReportsOnly)),
            Err(RetentionRegistryError::ReservedPolicyId {
                id: EpochRetentionPolicyId(0x0000)
            })
        );
        // extension + ReportsOnly -> accepted
        let registry = EpochRetentionPolicyRegistry::empty();
        assert_eq!(
            registry.register(stub(0x0100, EnforcementClass::ReportsOnly)),
            Ok(())
        );
        // extension + Refuses -> refused
        let registry = EpochRetentionPolicyRegistry::empty();
        assert_eq!(
            registry.register(stub(0x0100, EnforcementClass::Refuses)),
            Err(RetentionRegistryError::ExtensionCannotRefuse {
                id: EpochRetentionPolicyId(0x0100)
            })
        );
        // duplicate -> refused even when identical
        let registry = EpochRetentionPolicyRegistry::empty();
        assert_eq!(
            registry.register(stub(0x0002, EnforcementClass::ReportsOnly)),
            Ok(())
        );
        assert_eq!(
            registry.register(stub(0x0002, EnforcementClass::ReportsOnly)),
            Err(RetentionRegistryError::DuplicatePolicy {
                id: EpochRetentionPolicyId(0x0002)
            })
        );
    }

    #[test]
    fn get_refuses_an_unknown_id() {
        let registry = EpochRetentionPolicyRegistry::new();
        let missing = EpochRetentionPolicyId(0x0010);
        match registry.get(missing) {
            Ok(_) => panic!("reserved id must not resolve"),
            Err(error) => assert_eq!(error, RetentionRegistryError::UnknownPolicy { id: missing }),
        }
    }

    // ---------------------------------------------------------------------
    // R3 — the four canonical policies are registered at construction
    // ---------------------------------------------------------------------

    #[test]
    fn canonical_policies_match_the_r3_table() {
        let registry = EpochRetentionPolicyRegistry::new();
        let method_set_only = registry
            .get(EpochRetentionPolicyId::METHOD_SET_ONLY)
            .expect("METHOD_SET_ONLY registered");
        assert_eq!(
            method_set_only.id(),
            EpochRetentionPolicyId::METHOD_SET_ONLY
        );
        assert_eq!(method_set_only.enforcement(), EnforcementClass::ReportsOnly);
        assert_eq!(method_set_only.strength(), RetentionStrength::Unretained);
        assert_eq!(
            method_set_only.does_not_protect_against(),
            &[RetentionGap::EvictedEpochReuse, RetentionGap::RecordLoss]
        );

        let document_high_water = registry
            .get(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER)
            .expect("DOCUMENT_HIGH_WATER registered");
        assert_eq!(
            document_high_water.id(),
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER
        );
        assert_eq!(document_high_water.enforcement(), EnforcementClass::Refuses);
        assert_eq!(document_high_water.strength(), RetentionStrength::Marked);
        assert_eq!(
            document_high_water.does_not_protect_against(),
            &[RetentionGap::RecordLoss, RetentionGap::WholeChainRewrite]
        );

        let append_only_ledger = registry
            .get(EpochRetentionPolicyId::APPEND_ONLY_LEDGER)
            .expect("APPEND_ONLY_LEDGER registered");
        assert_eq!(
            append_only_ledger.id(),
            EpochRetentionPolicyId::APPEND_ONLY_LEDGER
        );
        assert_eq!(append_only_ledger.enforcement(), EnforcementClass::Refuses);
        assert_eq!(append_only_ledger.strength(), RetentionStrength::Ledgered);
        assert_eq!(
            append_only_ledger.does_not_protect_against(),
            &[
                RetentionGap::RecordLoss,
                RetentionGap::HolderMisreporting,
                RetentionGap::WholeChainRewrite
            ]
        );

        let mark_and_report = registry
            .get(EpochRetentionPolicyId::MARK_AND_REPORT)
            .expect("MARK_AND_REPORT registered");
        assert_eq!(
            mark_and_report.id(),
            EpochRetentionPolicyId::MARK_AND_REPORT
        );
        assert_eq!(mark_and_report.enforcement(), EnforcementClass::ReportsOnly);
        assert_eq!(mark_and_report.strength(), RetentionStrength::Marked);
        assert_eq!(
            mark_and_report.does_not_protect_against(),
            &[
                RetentionGap::EvictedEpochReuse,
                RetentionGap::RecordLoss,
                RetentionGap::HolderMisreporting,
                RetentionGap::WholeChainRewrite
            ]
        );

        // The Default registry is the same toolbox.
        let default = EpochRetentionPolicyRegistry::default();
        assert!(default
            .get(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER)
            .is_ok());
    }

    #[test]
    fn canonical_strength_is_pure_over_canonical_ids() {
        assert_eq!(
            canonical_strength(EpochRetentionPolicyId::METHOD_SET_ONLY),
            Some(RetentionStrength::Unretained)
        );
        assert_eq!(
            canonical_strength(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER),
            Some(RetentionStrength::Marked)
        );
        assert_eq!(
            canonical_strength(EpochRetentionPolicyId::APPEND_ONLY_LEDGER),
            Some(RetentionStrength::Ledgered)
        );
        assert_eq!(
            canonical_strength(EpochRetentionPolicyId::MARK_AND_REPORT),
            Some(RetentionStrength::Marked)
        );
        assert_eq!(canonical_strength(EpochRetentionPolicyId(0x0005)), None);
        assert_eq!(canonical_strength(EpochRetentionPolicyId(0x0100)), None);
    }

    // ---------------------------------------------------------------------
    // R2 — strength ordering and MarkAndReport semantics
    // ---------------------------------------------------------------------

    #[test]
    fn strength_orders_unretained_marked_ledgered() {
        assert!(RetentionStrength::Unretained < RetentionStrength::Marked);
        assert!(RetentionStrength::Marked < RetentionStrength::Ledgered);
    }

    #[test]
    fn mark_and_report_delegates_strength() {
        let wrapped_document = MarkAndReport::new(Arc::new(DocumentHighWater));
        assert_eq!(wrapped_document.strength(), RetentionStrength::Marked);
        assert_eq!(
            wrapped_document.enforcement(),
            EnforcementClass::ReportsOnly
        );

        let wrapped_ledger = MarkAndReport::new(Arc::new(AppendOnlyLedger));
        assert_eq!(wrapped_ledger.strength(), RetentionStrength::Ledgered);

        let wrapped_method_set = MarkAndReport::new(Arc::new(MethodSetOnly));
        assert_eq!(wrapped_method_set.strength(), RetentionStrength::Unretained);
    }

    #[test]
    fn mark_and_report_converts_refusals_to_marks() {
        let wrapper = MarkAndReport::new(Arc::new(DocumentHighWater));
        let stored = doc(None, vec![high_water("envelope-sign", 5)], vec![]);
        let incoming = doc(None, vec![], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            wrapper.admit(&input),
            Ok(EpochAdmission::AdmittedWithMark {
                mark: RetentionMark {
                    epoch: 5,
                    gap: RetentionGap::RecordLoss,
                }
            })
        );

        let wrapper = MarkAndReport::new(Arc::new(AppendOnlyLedger));
        let incoming = doc(
            None,
            vec![],
            vec![method(2, OperationalPurpose::EnvelopeSign, 7)],
        );
        let retained = [7u64];
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &retained,
        };
        assert_eq!(
            wrapper.admit(&input),
            Ok(EpochAdmission::AdmittedWithMark {
                mark: RetentionMark {
                    epoch: 7,
                    gap: RetentionGap::EvictedEpochReuse,
                }
            })
        );
    }

    #[test]
    fn mark_and_report_passes_indeterminate_through_as_err() {
        let wrapper = MarkAndReport::new(Arc::new(DocumentHighWater));
        let incoming = doc(
            None,
            vec![
                high_water("key-agreement", 1),
                high_water("envelope-sign", 2),
            ],
            vec![],
        );
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            wrapper.admit(&input),
            Err(EpochRetentionError::Indeterminate {
                reason: "high-water malformed"
            })
        );
    }

    // ---------------------------------------------------------------------
    // R3 — canonical policy admission behaviour
    // ---------------------------------------------------------------------

    #[test]
    fn method_set_only_always_admits() {
        let stored = doc(
            None,
            vec![high_water("envelope-sign", 9)],
            vec![method(2, OperationalPurpose::EnvelopeSign, 9)],
        );
        let incoming = doc(
            None,
            vec![high_water("envelope-sign", 1)],
            vec![method(3, OperationalPurpose::EnvelopeSign, 9)],
        );
        let retained = [9u64];
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &retained,
        };
        assert_eq!(MethodSetOnly.admit(&input), Ok(EpochAdmission::Admitted));
    }

    #[test]
    fn document_high_water_admission() {
        let policy = DocumentHighWater;

        // Sorted valid entries are admitted.
        let incoming = doc(
            None,
            vec![
                high_water("envelope-sign", 7),
                high_water("key-agreement", 3),
            ],
            vec![],
        );
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));

        // Unsorted and duplicate-purpose vectors are malformed.
        for malformed in [
            vec![
                high_water("key-agreement", 3),
                high_water("envelope-sign", 7),
            ],
            vec![
                high_water("envelope-sign", 3),
                high_water("envelope-sign", 4),
            ],
        ] {
            let incoming = doc(None, malformed, vec![]);
            let input = EpochAdmissionInput {
                stored: None,
                incoming: &incoming,
                retained_epochs: &[],
            };
            assert_eq!(
                policy.admit(&input),
                Err(EpochRetentionError::Indeterminate {
                    reason: "high-water malformed"
                })
            );
        }

        // A malformed stored vector is also refused.
        let stored = doc(
            None,
            vec![
                high_water("key-agreement", 3),
                high_water("envelope-sign", 7),
            ],
            vec![],
        );
        let incoming = doc(None, vec![], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::Indeterminate {
                reason: "high-water malformed"
            })
        );

        // Lowering a stored entry is an eviction of the stored epoch.
        let stored = doc(None, vec![high_water("envelope-sign", 7)], vec![]);
        let lowered = doc(None, vec![high_water("envelope-sign", 5)], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &lowered,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::EpochEvicted { epoch: 7 })
        );

        // Same or higher is admitted.
        for epoch in [7u64, 8] {
            let raised = doc(None, vec![high_water("envelope-sign", epoch)], vec![]);
            let input = EpochAdmissionInput {
                stored: Some(&stored),
                incoming: &raised,
                retained_epochs: &[],
            };
            assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));
        }

        // Dropping the purpose entirely is also an eviction.
        let empty = doc(None, vec![], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &empty,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::EpochEvicted { epoch: 7 })
        );

        // An incoming entry that does not cover an incoming derived method is
        // inconsistent.
        let incoming = doc(
            None,
            vec![high_water("envelope-sign", 3)],
            vec![method(2, OperationalPurpose::EnvelopeSign, 4)],
        );
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::Indeterminate {
                reason: "high-water malformed"
            })
        );

        // A stored derived method's epoch must be retained by incoming
        // high-water state even when stored had no entry for it.
        let stored = doc(
            None,
            vec![],
            vec![method(2, OperationalPurpose::EnvelopeSign, 5)],
        );
        let incoming = doc(None, vec![], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::EpochEvicted { epoch: 5 })
        );
        let incoming = doc(None, vec![high_water("envelope-sign", 5)], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));

        // `admit` never mutates the incoming document.
        let incoming = doc(None, vec![high_water("envelope-sign", 7)], vec![]);
        let before = incoming.clone();
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));
        assert_eq!(incoming, before);
    }

    #[test]
    fn append_only_ledger_admission() {
        let policy = AppendOnlyLedger;

        // An incoming epoch the ledger already holds is a reuse.
        let incoming = doc(
            None,
            vec![],
            vec![method(2, OperationalPurpose::EnvelopeSign, 7)],
        );
        let retained = [4u64, 7];
        let input = EpochAdmissionInput {
            stored: None,
            incoming: &incoming,
            retained_epochs: &retained,
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::EpochReused { epoch: 7 })
        );

        // A stored epoch dropped from incoming and absent from the ledger is
        // an eviction.
        let stored = doc(
            None,
            vec![],
            vec![method(2, OperationalPurpose::EnvelopeSign, 5)],
        );
        let incoming = doc(None, vec![], vec![]);
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(
            policy.admit(&input),
            Err(EpochRetentionError::EpochEvicted { epoch: 5 })
        );

        // The ledger retaining the epoch permits the eviction.
        let retained = [5u64];
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &retained,
        };
        assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));

        // A stored epoch still present in incoming is not an eviction.
        let incoming = doc(
            None,
            vec![],
            vec![method(3, OperationalPurpose::EnvelopeSign, 5)],
        );
        let input = EpochAdmissionInput {
            stored: Some(&stored),
            incoming: &incoming,
            retained_epochs: &[],
        };
        assert_eq!(policy.admit(&input), Ok(EpochAdmission::Admitted));
    }

    // ---------------------------------------------------------------------
    // R4/R5 — resolve_for_document
    // ---------------------------------------------------------------------

    #[test]
    fn resolve_for_document_enforces_selection_shape_in_every_regime() {
        let registry = EpochRetentionPolicyRegistry::new();
        let none = doc(None, vec![], vec![]);
        let policy = doc(
            policy_selection(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER),
            vec![],
            vec![],
        );
        let scope = doc(scope_selection(), vec![], vec![]);
        let incoming_policy = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;

        // ChainFixed requires None on both sides.
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ChainFixed,
                None,
                &policy,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ChainFixed,
                Some(&policy),
                &none,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ChainFixed,
                None,
                &scope,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );

        // DocumentNamed requires Policy(_) on incoming and on stored.
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &none,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &scope,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&none),
                &policy,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&scope),
                &policy,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );

        // ScopeMapped requires Scope(_) on incoming and on stored.
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ScopeMapped,
                None,
                &none,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ScopeMapped,
                None,
                &policy,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ScopeMapped,
                Some(&policy),
                &scope,
                None,
                incoming_policy,
                None,
            )),
            RetentionSelectionError::InvalidSelection
        );
    }

    #[test]
    fn resolve_under_document_named_checks_binding_and_floor() {
        let registry = EpochRetentionPolicyRegistry::new();
        let high_water = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
        let method_set = EpochRetentionPolicyId::METHOD_SET_ONLY;
        let ledger = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let mark_and_report = EpochRetentionPolicyId::MARK_AND_REPORT;

        // First write naming a canonical policy succeeds.
        let incoming = doc(policy_selection(high_water), vec![], vec![]);
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::DocumentNamed,
                    None,
                    &incoming,
                    None,
                    high_water,
                    None,
                )
                .expect("first write resolves")
                .id(),
            high_water
        );

        // Supplied incoming id contradicting the document.
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &incoming,
                None,
                method_set,
                None,
            )),
            RetentionSelectionError::PolicyIdMismatch {
                supplied: method_set,
                document: high_water,
            }
        );

        // Supplied stored id contradicting the stored document.
        let stored = doc(policy_selection(high_water), vec![], vec![]);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&stored),
                &incoming,
                Some(method_set),
                high_water,
                None,
            )),
            RetentionSelectionError::PolicyIdMismatch {
                supplied: method_set,
                document: high_water,
            }
        );

        // Unknown policy id.
        let unknown = EpochRetentionPolicyId(0x0010);
        let incoming_unknown = doc(policy_selection(unknown), vec![], vec![]);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &incoming_unknown,
                None,
                unknown,
                None,
            )),
            RetentionSelectionError::UnknownPolicy { id: unknown }
        );

        // Extension id is not selectable on a first write...
        let extension = EpochRetentionPolicyId(0x0100);
        let incoming_extension = doc(policy_selection(extension), vec![], vec![]);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &incoming_extension,
                None,
                extension,
                None,
            )),
            RetentionSelectionError::ExtensionPolicyNotSelectable { policy: extension }
        );
        // ...and with a stored predecessor.
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&stored),
                &incoming_extension,
                Some(high_water),
                extension,
                None,
            )),
            RetentionSelectionError::ExtensionPolicyNotSelectable { policy: extension }
        );

        // Chain floor applies on a first write too.
        let incoming_method_set = doc(policy_selection(method_set), vec![], vec![]);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                None,
                &incoming_method_set,
                None,
                method_set,
                Some(high_water),
            )),
            RetentionSelectionError::BelowChainFloor {
                policy: method_set,
                floor: high_water,
                policy_strength: RetentionStrength::Unretained,
                floor_strength: RetentionStrength::Marked,
            }
        );

        // Canonical downgrade reports both ids and strengths.
        let stored_ledger = doc(policy_selection(ledger), vec![], vec![]);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::DocumentNamed,
                Some(&stored_ledger),
                &incoming_method_set,
                Some(ledger),
                method_set,
                None,
            )),
            RetentionSelectionError::RetentionDowngrade {
                from: ledger,
                to: method_set,
                from_strength: RetentionStrength::Ledgered,
                to_strength: RetentionStrength::Unretained,
            }
        );

        // Strength is the comparator, not id order: MARK_AND_REPORT (0x0004,
        // Marked) -> APPEND_ONLY_LEDGER (0x0003, Ledgered) is an upgrade.
        let stored_mark = doc(policy_selection(mark_and_report), vec![], vec![]);
        let incoming_ledger = doc(policy_selection(ledger), vec![], vec![]);
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::DocumentNamed,
                    Some(&stored_mark),
                    &incoming_ledger,
                    Some(mark_and_report),
                    ledger,
                    None,
                )
                .expect("upgrade accepted")
                .id(),
            ledger
        );

        // C9.3: moving from an extension stored id to a canonical incoming one
        // is always permitted, even when the extension id is not registered.
        let stored_extension = doc(policy_selection(extension), vec![], vec![]);
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::DocumentNamed,
                    Some(&stored_extension),
                    &incoming,
                    Some(extension),
                    high_water,
                    None,
                )
                .expect("extension -> canonical permitted")
                .id(),
            high_water
        );
    }

    #[test]
    fn resolve_under_chain_fixed_is_vacuous_for_floor_and_downgrade() {
        let registry = EpochRetentionPolicyRegistry::new();
        let high_water = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
        let method_set = EpochRetentionPolicyId::METHOD_SET_ONLY;
        let ledger = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let none = doc(None, vec![], vec![]);
        // Incoming policy is stronger than floor and stronger than the stored
        // id, but ChainFixed does not compare either.
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::ChainFixed,
                    Some(&none),
                    &none,
                    Some(method_set),
                    ledger,
                    Some(high_water),
                )
                .expect("ChainFixed floor is vacuous")
                .id(),
            ledger
        );
        // Even a nominal downgrade is not refused under ChainFixed.
        let incoming_method_set = doc(None, vec![], vec![]);
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::ChainFixed,
                    Some(&none),
                    &incoming_method_set,
                    Some(ledger),
                    method_set,
                    None,
                )
                .expect("ChainFixed downgrade is vacuous")
                .id(),
            method_set
        );
    }

    #[test]
    fn resolve_under_scope_mapped_checks_only_shape_and_resolution() {
        let registry = EpochRetentionPolicyRegistry::new();
        let high_water = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
        let method_set = EpochRetentionPolicyId::METHOD_SET_ONLY;
        let ledger = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let stored = doc(scope_selection(), vec![], vec![]);
        let incoming = doc(scope_selection(), vec![], vec![]);
        // Registry does not enforce extension, floor or downgrade under
        // ScopeMapped; it checks shape and resolves the incoming id.
        assert_eq!(
            registry
                .resolve_for_document(
                    BindingRegime::ScopeMapped,
                    Some(&stored),
                    &incoming,
                    Some(ledger),
                    method_set,
                    Some(high_water),
                )
                .expect("registry resolves without floor check")
                .id(),
            method_set
        );
        let unknown = EpochRetentionPolicyId(0x0010);
        assert_eq!(
            selection_err(registry.resolve_for_document(
                BindingRegime::ScopeMapped,
                Some(&stored),
                &incoming,
                None,
                unknown,
                None,
            )),
            RetentionSelectionError::UnknownPolicy { id: unknown }
        );
    }

    #[test]
    fn scope_mapped_boundary_helper_enforces_floor_extension_and_downgrade() {
        let registry = EpochRetentionPolicyRegistry::new();
        let high_water = EpochRetentionPolicyId::DOCUMENT_HIGH_WATER;
        let method_set = EpochRetentionPolicyId::METHOD_SET_ONLY;
        let ledger = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        let extension = EpochRetentionPolicyId(0x0100);

        // Extension selection refused on first write and with a predecessor.
        assert_eq!(
            selection_err(enforce_scope_mapped_selection(
                &registry, None, extension, None,
            )),
            RetentionSelectionError::ExtensionPolicyNotSelectable { policy: extension }
        );
        assert_eq!(
            selection_err(enforce_scope_mapped_selection(
                &registry,
                Some(ledger),
                extension,
                None,
            )),
            RetentionSelectionError::ExtensionPolicyNotSelectable { policy: extension }
        );

        // Below floor.
        assert_eq!(
            selection_err(enforce_scope_mapped_selection(
                &registry,
                None,
                method_set,
                Some(high_water),
            )),
            RetentionSelectionError::BelowChainFloor {
                policy: method_set,
                floor: high_water,
                policy_strength: RetentionStrength::Unretained,
                floor_strength: RetentionStrength::Marked,
            }
        );

        // Downgrade over the resolved ids.
        assert_eq!(
            selection_err(enforce_scope_mapped_selection(
                &registry,
                Some(ledger),
                method_set,
                None,
            )),
            RetentionSelectionError::RetentionDowngrade {
                from: ledger,
                to: method_set,
                from_strength: RetentionStrength::Ledgered,
                to_strength: RetentionStrength::Unretained,
            }
        );

        // C9.3: extension stored id -> canonical incoming is permitted.
        assert_eq!(
            enforce_scope_mapped_selection(&registry, Some(extension), high_water, None,)
                .expect("extension -> canonical permitted")
                .id(),
            high_water
        );

        // Unknown incoming id.
        let unknown = EpochRetentionPolicyId(0x0010);
        assert_eq!(
            selection_err(enforce_scope_mapped_selection(
                &registry, None, unknown, None,
            )),
            RetentionSelectionError::UnknownPolicy { id: unknown }
        );
    }

    // ---------------------------------------------------------------------
    // R4 — snapshot
    // ---------------------------------------------------------------------

    #[test]
    fn snapshot_freezes_registry_contents() {
        let registry = EpochRetentionPolicyRegistry::new();
        let snapshot = EpochRetentionPolicySnapshot::of(&registry);
        let extension = EpochRetentionPolicyId(0x0100);
        assert!(snapshot.get(extension).is_none());
        assert_eq!(
            snapshot
                .get(EpochRetentionPolicyId::DOCUMENT_HIGH_WATER)
                .expect("canonical frozen")
                .id(),
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER
        );

        registry
            .register(stub(0x0100, EnforcementClass::ReportsOnly))
            .expect("extension registry accepts ReportsOnly");
        assert!(snapshot.get(extension).is_none(), "snapshot is frozen");
        assert_eq!(
            registry.get(extension).expect("live registry has it").id(),
            extension
        );
    }
}
