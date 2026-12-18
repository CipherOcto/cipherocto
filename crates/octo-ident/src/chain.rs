//! Typed chain-namespace substrate (RFC-0010 §ChainId Namespace
//! Extension).
//!
//! `ChainId` is the literal-string handle (operational ergonomics);
//! `ChainNamespace` is the canonical typed representation that anchors
//! the BLAKE3-256 chain derivation domain. The two are linked via
//! `ChainId::namespace()` which resolves any literal against the
//! RFC-allocated namespace table.
//!
//! # RFC-0010 (additive on v1.3)
//!
//! v1.3 ships `pub struct ChainId(pub String)` as a stringly-typed
//! newtype. v1.4 adds:
//!
//! 1. RFC-allocated namespace constants (per
//!    `docs/architecture/design-principles.md` §Extension over enumeration).
//! 2. `Namespace` newtype wrapper with 17-byte canonical serialization.
//! 3. Validation at the type boundary: `ChainId::new` returns
//!    `Result<Self, ChainNamespaceError>`; `ChainId::new_unchecked`
//!    preserves v1.3 escape behavior for internal callers.
//!
//! # Layer discipline
//!
//! Per `docs/architecture/design-principles.md`:
//! - `octo-ident` (Layer B) — `ChainId` + `ChainNamespace` + error.
//! - `quota-router-storage` (Layer B-adjacent) — `StoolapDidRegistry`
//!   gains `chain_id` column in a follow-on migration.
//! - `octo-identity-resolver-node` (Layer C) — `IdentityResolverConfig`
//!   gains `chains: Vec<ChainId>` slot in a follow-on mission.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use octo_determin::dcs::{
    dcs_serialize_bytes, dcs_serialize_enum, dcs_serialize_string, dcs_serialize_struct,
    dcs_serialize_u32, dcs_serialize_u64,
};
use octo_scope::{ScopeId, ScopeKind};
use thiserror::Error;

use crate::derived_identity::{request_context, ProofContext, ProofPurpose};
use crate::governance_model::GovernanceModelId;
use crate::mission::{MissionDescriptorSettings, MissionId};
use crate::retention::{
    canonical_strength, BindingRegime, EpochRetentionPolicyId, EpochRetentionPolicySnapshot,
    RetentionStrength,
};

/// Maximum allowed chain-namespace literal length.
///
/// 64 chars is enough for any RFC-allocated namespace handle
/// (e.g. `cipherocto-mainnet` = 18 chars) + user-extension handles.
pub const MAX_NAMESPACE_LEN: usize = 64;

/// BLAKE3-256 domain separator for chain-namespace tag derivation.
///
/// Per RFC-0010 §ChainId Namespace Extension: tag = first 15 bytes
/// of `BLAKE3(BINDING_DOMAIN || literal)`. The domain separator pins the
/// tag derivation to a specific protocol version so a future RFC can
/// re-allocate the tag space without colliding with prior literals.
const CHAIN_NAMESPACE_BINDING_DOMAIN: &[u8] = b"cipherocto/chain-namespace/v1";

/// Precomputed BLAKE3-256(CHAIN_NAMESPACE_BINDING_DOMAIN ||
/// "cipherocto-mainnet"), truncated to 15 bytes.
///
/// Used by the RFC-allocated `CIPHEROCTO_MAINNET` namespace tag.
/// Pinned as a `const` so the canonical bytes can be asserted in
/// test vectors without re-computing the hash at test time.
pub const CIPHEROCTO_MAINNET_TAG: [u8; 15] = [
    0xeb, 0x30, 0x71, 0xb5, 0xe1, 0x13, 0x33, 0x0c, 0x87, 0x63, 0x09, 0x54, 0xe3, 0xcc, 0x08,
];

/// Precomputed BLAKE3-256(CHAIN_NAMESPACE_BINDING_DOMAIN ||
/// "cipherocto-testnet"), truncated to 15 bytes.
///
/// Used by the RFC-allocated `CIPHEROCTO_TESTNET` namespace tag
/// (RFC-0010 §Second RFC-allocated namespace).
pub const CIPHEROCTO_TESTNET_TAG: [u8; 15] = [
    0x8a, 0x53, 0xa1, 0xe2, 0xa8, 0xba, 0xfe, 0xfd, 0x09, 0xd6, 0x5f, 0x08, 0xb6, 0x34, 0x2d,
];

/// All RFC-allocated chain-namespace tags (RFC-0010).
///
/// Production CipherOcto deployments MUST use a tag from this table;
/// user-extension chains fall in the `User` variant and require
/// operator attestation per RFC-0862 §Governance.
pub const RFC_CHAIN_NAMESPACES: &[[u8; 15]] = &[CIPHEROCTO_MAINNET_TAG, CIPHEROCTO_TESTNET_TAG];

/// Literal handle for the canonical mainnet namespace.
pub const CIPHEROCTO_MAINNET: &str = "cipherocto-mainnet";

/// Literal handle for the RFC-allocated test-network namespace
/// (RFC-0010 §Second RFC-allocated namespace).
pub const CIPHEROCTO_TESTNET: &str = "cipherocto-testnet";

/// Typed chain-namespace discriminator (RFC-0010).
///
/// v1.3 ships `ChainId` as a stringly-typed `pub struct ChainId(pub String)`.
/// v1.4 ADDS validation at construction time (`ChainId::new` now returns
/// `Result<Self, ChainNamespaceError>`) but the underlying type stays
/// `String` — v1.3 callers using `ChainId::new_unchecked` (preserved as
/// an escape hatch) continue to work verbatim.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(
    feature = "borsh",
    derive(borsh::BorshSerialize, borsh::BorshDeserialize)
)]
pub struct ChainId(pub String);

impl ChainId {
    /// Construct a `ChainId` from a literal string. Validates the
    /// namespace shape per RFC-0010 §Validation:
    /// - non-empty
    /// - length ≤ [`MAX_NAMESPACE_LEN`] (64 chars)
    /// - no control characters
    ///
    /// v1.3 callers using `ChainId::new(s)` with a valid literal
    /// (`"cipherocto-mainnet"`, `"partner-mainnet"`, etc.) gain a
    /// stricter constructor that rejects previously-accepted malformed
    /// inputs (empty string, control chars, > 64 chars).
    ///
    /// # Errors
    /// - `ChainNamespaceError::Empty` if `s.is_empty()`.
    /// - `ChainNamespaceError::TooLong { len, max }` if `s.len() > 64`.
    /// - `ChainNamespaceError::ControlChar(c)` if any char is a control
    ///   character (`c.is_control()`).
    pub fn new(s: impl Into<String>) -> Result<Self, ChainNamespaceError> {
        let inner = s.into();
        Self::validate(&inner)?;
        Ok(Self(inner))
    }

    /// Wrap a literal string WITHOUT validation. Internal use only —
    /// the produced `ChainId` may fail later validation paths.
    /// Prefer `ChainId::new` for all external entry points.
    ///
    /// This is the v1.3 escape hatch preserved verbatim per
    /// RFC-0010 §Compatibility.
    #[must_use]
    pub fn new_unchecked(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    /// Borrow the inner string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 32-byte canonical BLAKE3-256 derivation for storage PK use
    /// (RFC-0010 §32-byte addendum).
    ///
    /// `as_bytes = BLAKE3("cipherocto/chain/v1/" || chain_string)`
    ///
    /// Domain-separator convention matches `AssetId::as_bytes`
    /// (`"cipherocto/asset/v1/"`) and `vault_id`
    /// (`"cipherocto/vault/v1/"`) per Layer A frozen substrate
    /// pattern (§20.3.2). Storage column type `BLOB(32)` (per
    /// RFC-0960 + RFC-0900) carries this 32-byte form.
    /// Coexists with `canonical_bytes()` 17-byte form (RFC-0010
    /// v1.4) — both serve distinct purposes (storage PK vs
    /// WAL/audit log wire form).
    #[must_use]
    pub fn as_bytes(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"cipherocto/chain/v1/");
        hasher.update(self.0.as_bytes());
        *hasher.finalize().as_bytes()
    }

    /// Resolve the `ChainId` to its `ChainNamespace`.
    ///
    /// The RFC-allocated constant table (`RFC_CHAIN_NAMESPACES`) is
    /// consulted first; user-extension chains parse through the
    /// `User` variant. The length byte in the canonical encoding
    /// disambiguates same-tag-different-length collisions (per
    /// RFC-0010 TV-8).
    ///
    /// # Errors
    /// Returns `ChainNamespaceError` variants if the underlying
    /// literal fails validation. Validation runs in `from_literal`
    /// before the tag derivation so malformed literals are rejected
    /// before any hashing.
    pub fn namespace(&self) -> Result<ChainNamespace, ChainNamespaceError> {
        ChainNamespace::from_literal(&self.0)
    }

    /// Validate the namespace literal shape (length + control chars).
    /// Pure function; called by `ChainId::new` + `ChainNamespace::from_literal`.
    fn validate(s: &str) -> Result<(), ChainNamespaceError> {
        if s.is_empty() {
            return Err(ChainNamespaceError::Empty);
        }
        if s.len() > MAX_NAMESPACE_LEN {
            return Err(ChainNamespaceError::TooLong {
                len: s.len(),
                max: MAX_NAMESPACE_LEN,
            });
        }
        for c in s.chars() {
            if c.is_control() {
                return Err(ChainNamespaceError::ControlChar(c));
            }
        }
        Ok(())
    }
}

impl std::fmt::Display for ChainId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Default for ChainId {
    /// Defaults to the canonical mainnet namespace (RFC-0010 §Compatibility).
    fn default() -> Self {
        // SAFETY: `CIPHEROCTO_MAINNET` is a 17-char literal that passes
        // `ChainId::validate` (non-empty, ≤ 64 chars, no control chars).
        // We use `new_unchecked` here to avoid unwrap at the `Default`
        // trait impl boundary — the `CIPHEROCTO_MAINNET` literal is
        // a compile-time const so the validate-then-unwrap path would
        // be a no-op assertion.
        Self::new_unchecked(CIPHEROCTO_MAINNET)
    }
}

/// RFC-allocated namespace discriminant (per
/// `docs/architecture/design-principles.md` §Extension over enumeration).
///
/// 128-bit UUID discriminator pattern adapted to a 17-byte canonical
/// form. The variant byte picks the namespace class (RFC vs user vs
/// reserved); the 15-byte tag is the BLAKE3 truncation; the length
/// byte disambiguates same-tag-different-length collisions.
///
/// Layout:
///
/// ```text
/// [ variant: u8 (Rfc=0x01 | User=0x02 | Reserved=0x00/0x03-0xFF)
/// | tag: [u8; 15]
/// | length: u8 ]
/// ```
///
/// Canonical serialization = 17 bytes
/// (`ChainNamespace::canonical_bytes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChainNamespace {
    variant: NamespaceVariant,
    tag: [u8; 15],
    length: u8,
}

impl ChainNamespace {
    /// Resolve an RFC-0010 literal (`"cipherocto-mainnet"`, etc.) to
    /// its typed `ChainNamespace`.
    ///
    /// Returns the `Rfc` variant for tags in `RFC_CHAIN_NAMESPACES`
    /// (after validation), the `User` variant for unrecognized but
    /// valid literals. The length byte is the literal length as `u8`
    /// (must fit in a `u8`; the validation rule `len <= 64` guarantees
    /// this).
    ///
    /// # Errors
    /// - `ChainNamespaceError::Empty` / `TooLong` / `ControlChar` if
    ///   the literal fails `ChainId::validate`.
    pub fn from_literal(literal: &str) -> Result<Self, ChainNamespaceError> {
        ChainId::validate(literal)?;
        let tag = compute_namespace_tag(literal);
        let variant = if RFC_CHAIN_NAMESPACES.contains(&tag) {
            NamespaceVariant::Rfc
        } else {
            NamespaceVariant::User
        };
        Ok(Self {
            variant,
            tag,
            length: literal.len() as u8,
        })
    }

    /// 17-byte canonical serialization (used in WAL entries,
    /// `GovernanceAttestation.chain_id` field, RPC audit logs).
    #[must_use]
    pub fn canonical_bytes(&self) -> [u8; 17] {
        let mut out = [0u8; 17];
        out[0] = self.variant as u8;
        out[1..16].copy_from_slice(&self.tag);
        out[16] = self.length;
        out
    }

    /// Reverse of `canonical_bytes`. Returns `Err` on unknown variant.
    ///
    /// # Errors
    /// - `ChainNamespaceError::ReservedVariant(v)` if `bytes[0]` is
    ///   not `0x01` (Rfc) or `0x02` (User).
    pub fn from_canonical_bytes(bytes: &[u8; 17]) -> Result<Self, ChainNamespaceError> {
        let variant = match bytes[0] {
            0x01 => NamespaceVariant::Rfc,
            0x02 => NamespaceVariant::User,
            v => return Err(ChainNamespaceError::ReservedVariant(v)),
        };
        let mut tag = [0u8; 15];
        tag.copy_from_slice(&bytes[1..16]);
        Ok(Self {
            variant,
            tag,
            length: bytes[16],
        })
    }

    /// Variant tag (Rfc, User, Reserved).
    #[must_use]
    pub fn variant(&self) -> NamespaceVariant {
        self.variant
    }

    /// 15-byte BLAKE3 truncation.
    #[must_use]
    pub fn tag(&self) -> &[u8; 15] {
        &self.tag
    }

    /// Literal length (the original `&str` length that produced this
    /// namespace; same-tag-different-length disambiguator).
    #[must_use]
    pub fn length(&self) -> u8 {
        self.length
    }
}

/// Namespace variant (RFC-0010 §Data Structures).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NamespaceVariant {
    /// Reserved for future amendments (variant byte `0x00`,
    /// `0x03`-`0xFF`).
    Reserved = 0x00,
    /// RFC-allocated namespace (variant byte `0x01`).
    Rfc = 0x01,
    /// User-extension namespace (variant byte `0x02`).
    User = 0x02,
}

impl NamespaceVariant {
    /// Round-trip a variant to/from its canonical byte.
    #[must_use]
    pub fn as_byte(self) -> u8 {
        self as u8
    }
}

/// Errors from `ChainId` / `ChainNamespace` validation.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ChainNamespaceError {
    /// Empty namespace literal.
    #[error("empty chain namespace")]
    Empty,

    /// Namespace literal exceeds [`MAX_NAMESPACE_LEN`] (64) chars.
    #[error("chain namespace too long: {len} > max {max}")]
    TooLong {
        /// Observed length.
        len: usize,
        /// Maximum allowed.
        max: usize,
    },

    /// Namespace literal contains a control character.
    #[error("chain namespace contains control character: {0:?}")]
    ControlChar(char),

    /// Reserved namespace variant byte at `from_canonical_bytes` time.
    #[error("reserved namespace variant: {0}")]
    ReservedVariant(u8),
}

/// Compute the 15-byte BLAKE3 namespace tag for a literal.
///
/// Tag = first 15 bytes of `BLAKE3(CHAIN_NAMESPACE_BINDING_DOMAIN || literal)`.
/// Domain separator pins the tag space to RFC-0010 so a future
/// RFC can re-allocate without colliding with prior literals.
fn compute_namespace_tag(literal: &str) -> [u8; 15] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CHAIN_NAMESPACE_BINDING_DOMAIN);
    hasher.update(literal.as_bytes());
    let full = hasher.finalize();
    let bytes = full.as_bytes();
    let mut tag = [0u8; 15];
    tag.copy_from_slice(&bytes[..15]);
    tag
}

// -----------------------------------------------------------------------------
// RFC-0985 — the configuration carrier
// -----------------------------------------------------------------------------

/// The bounds a mission may narrow and never widen (RFC-0985 §C1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionBounds {
    /// The weakest retention policy a mission may select.
    pub min_retention_policy: EpochRetentionPolicyId,
    /// The largest participant count a mission may set. Zero means unlimited.
    pub max_participants: u32,
    /// The longest lifetime a mission may set, in epochs. Zero means permanent.
    pub max_ttl_epochs: u64,
    /// The governance models a mission may choose among.
    pub permitted_governance_models: Vec<GovernanceModelId>,
}

/// A chain's configuration. Replaced whole, never patched (RFC-0985 §C1.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainParams {
    /// Which regime resolves the retention policy.
    pub retention_regime: BindingRegime,
    /// The policy named by the chain. Consulted under `ChainFixed`, and the
    /// floor under `DocumentNamed` / `ScopeMapped`.
    pub retention_policy: EpochRetentionPolicyId,
    /// The policy each identity scope resolves to, consulted under
    /// `ScopeMapped`. A scope absent from this map resolves to nothing.
    pub retention_scope_policy: BTreeMap<ScopeId, EpochRetentionPolicyId>,
    /// The governance model whose approval the executor requires. Must equal
    /// `AmendmentAuthority::governance_model` (RFC-0985 §C1.5).
    pub governance_model: GovernanceModelId,
    /// The number of finalized blocks one epoch spans. At least 1.
    pub blocks_per_epoch: u64,
    /// The chain's declared epoch duration in milliseconds. A rendering hint
    /// only; it does not produce the epoch index (RFC-0985 §C1.6).
    pub epoch_length_ms: u64,
    /// Epochs between an amendment's approval and its application. At least 1.
    pub amendment_delay_epochs: u64,
    /// What a mission may narrow.
    pub mission_bounds: MissionBounds,
}

/// Who may amend a chain's params, and under whose approval (RFC-0985 §C1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmendmentAuthority {
    /// The identity whose root key signs a params amendment.
    pub authority_did: String,
    /// The governance model that must approve the proposal carrying it. This
    /// field is authoritative and fixed at genesis (RFC-0985 §C1.5).
    pub governance_model: GovernanceModelId,
}

/// The one binding that introduces a chain's configuration (RFC-0985 §C1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainGenesis {
    /// The chain this configuration belongs to.
    pub chain_id: ChainId,
    /// The epoch at which the chain begins. Never `RESERVED_EPOCH`.
    pub genesis_epoch: u64,
    /// The initial configuration.
    pub params: ChainParams,
    /// The only authority permitted to amend it.
    pub amendment_authority: AmendmentAuthority,
}

impl ChainGenesis {
    /// Validate the genesis params against a frozen retention registry
    /// snapshot.
    ///
    /// This is a convenience over [`ChainParams::validate`] that supplies the
    /// genesis epoch and genesis authority as the validation context. Per
    /// RFC-0985 §C11.3 this validates the genesis value's params; it does not
    /// claim a genesis-time refusal boundary for a chain that has no genesis
    /// record at all — that refusal is `UnconfiguredChain` at the first write.
    ///
    /// # Errors
    /// Returns the first [`ParamsViolation`] `params.validate` reports.
    pub fn validate(&self, snapshot: &EpochRetentionPolicySnapshot) -> Result<(), ParamsViolation> {
        let ctx = ParamsValidationContext {
            genesis_epoch: self.genesis_epoch,
            authority: &self.amendment_authority,
            retention_registry: snapshot,
        };
        self.params.validate(&ctx)
    }
}

/// The inputs [`ChainParams::validate`] reads (RFC-0985 §C1).
pub struct ParamsValidationContext<'a> {
    /// The chain's genesis epoch: the `ChainGenesis.genesis_epoch` being bound
    /// at genesis, or the stored genesis epoch on an amendment.
    pub genesis_epoch: u64,
    /// The authority the check runs against: the authority being bound at
    /// genesis, or the stored authority on an amendment.
    pub authority: &'a AmendmentAuthority,
    /// A frozen view of the retention-policy registry (RFC-0984 §R4), taken
    /// before the call. Validation never reads the live registry.
    pub retention_registry: &'a EpochRetentionPolicySnapshot,
}

/// Why a replacement `ChainParams` value was refused (RFC-0985 §C2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ParamsViolation {
    /// The `ctx.genesis_epoch` is the reserved zero.
    #[error("genesis_epoch is the reserved zero")]
    ReservedEpoch,
    /// An epoch length of zero has no boundary to apply at. `epoch_length_ms`
    /// is a rendering hint and not the epoch's divisor (RFC-0985 §C1.6).
    #[error("epoch_length_ms is zero")]
    ZeroEpochLength,
    /// A zero divisor would make the epoch index undefined. The authoritative
    /// epoch parameter is `blocks_per_epoch`, not `epoch_length_ms` (§C1.6).
    #[error("blocks_per_epoch is zero")]
    ZeroBlocksPerEpoch,
    /// The params' restated model differs from the authority's (§C1.5).
    #[error("params governance_model differs from the amendment authority's")]
    AuthorityModelMismatch,
    /// A zero delay would apply an amendment in the epoch it was accepted.
    #[error("amendment_delay_epochs is zero")]
    ZeroAmendmentDelay,
    /// A canonical id outside its allocated band.
    #[error("an id is outside its allocated band")]
    UnallocatedId,
    /// The mission floor is weaker than the chain's own policy.
    #[error("mission retention floor is weaker than the chain's own policy")]
    MissionBoundBelowFloor,
    /// The permitted governance models omit the chain's own, or are empty.
    #[error("permitted_governance_models omits the chain's governance model or is empty")]
    GovernanceModelNotPermitted,
    /// A scope key in the scope-to-policy map is not an `IDENTITY` scope.
    #[error("a retention_scope_policy scope key is not an IDENTITY scope")]
    UnallocatedScopeKind,
    /// The chain's own `retention_policy` is not a canonical id, so the
    /// chain's floor has no comparable strength (RFC-0985 §C1.2, §C9.1).
    #[error("the chain's retention_policy is not a canonical id")]
    ChainPolicyNotCanonical,
}

impl ChainParams {
    /// Validate the replacement value against the full context (RFC-0985
    /// §C1.2). Refuses the conditions in the §C1.2 table.
    ///
    /// The band checks precede the strength comparisons, and the permitted
    /// governance models check precedes the authority-model check, so an input
    /// carrying exactly one violation yields that violation's variant.
    ///
    /// # Reads
    /// Only `self` and `ctx`: ids and strengths are resolved through the
    /// frozen `ctx.retention_registry` snapshot, never a live registry.
    ///
    /// # Errors
    /// Returns the first matching [`ParamsViolation`].
    pub fn validate(&self, ctx: &ParamsValidationContext<'_>) -> Result<(), ParamsViolation> {
        // Row order follows RFC-0985 §C1.2.
        if ctx.genesis_epoch == octo_time::epoch::RESERVED_EPOCH {
            return Err(ParamsViolation::ReservedEpoch);
        }
        if self.blocks_per_epoch == 0 {
            return Err(ParamsViolation::ZeroBlocksPerEpoch);
        }
        if self.epoch_length_ms == 0 {
            return Err(ParamsViolation::ZeroEpochLength);
        }
        if self.amendment_delay_epochs == 0 {
            return Err(ParamsViolation::ZeroAmendmentDelay);
        }

        // Band checks. A reserved id is outside every allocated band and is
        // refused as UnallocatedId. An extension id has no canonical strength
        // (RFC-0985 §C9.1): for the chain's own policy that is
        // ChainPolicyNotCanonical, for the mission floor it is
        // MissionBoundBelowFloor, and in the scope map an extension id is
        // allowed (only reserved ids are refused there).
        if self.retention_policy.is_reserved() {
            return Err(ParamsViolation::UnallocatedId);
        }
        if self.retention_policy.is_extension() {
            return Err(ParamsViolation::ChainPolicyNotCanonical);
        }
        if self.mission_bounds.min_retention_policy.is_reserved() {
            return Err(ParamsViolation::UnallocatedId);
        }
        if self.mission_bounds.min_retention_policy.is_extension() {
            return Err(ParamsViolation::MissionBoundBelowFloor);
        }
        for policy in self.retention_scope_policy.values() {
            if policy.is_reserved() {
                return Err(ParamsViolation::UnallocatedId);
            }
        }
        if self.governance_model.is_reserved() {
            return Err(ParamsViolation::UnallocatedId);
        }
        for model in &self.mission_bounds.permitted_governance_models {
            if model.is_reserved() {
                return Err(ParamsViolation::UnallocatedId);
            }
        }

        // Strength comparisons use RetentionStrength from the frozen snapshot,
        // never the id's Ord (RFC-0985 §C1.2).
        let chain_policy = ctx
            .retention_registry
            .get(self.retention_policy)
            .ok_or(ParamsViolation::ChainPolicyNotCanonical)?;
        let chain_strength: RetentionStrength = chain_policy.strength();

        let mission_min = ctx
            .retention_registry
            .get(self.mission_bounds.min_retention_policy)
            .ok_or(ParamsViolation::MissionBoundBelowFloor)?;
        let min_strength: RetentionStrength = mission_min.strength();
        if min_strength < chain_strength {
            return Err(ParamsViolation::MissionBoundBelowFloor);
        }

        if self.mission_bounds.permitted_governance_models.is_empty()
            || !self
                .mission_bounds
                .permitted_governance_models
                .contains(&self.governance_model)
        {
            return Err(ParamsViolation::GovernanceModelNotPermitted);
        }
        if self.governance_model != ctx.authority.governance_model {
            return Err(ParamsViolation::AuthorityModelMismatch);
        }
        for scope in self.retention_scope_policy.keys() {
            if scope.kind != ScopeKind::IDENTITY {
                return Err(ParamsViolation::UnallocatedScopeKind);
            }
        }
        Ok(())
    }
}

/// An amendment accepted but not yet active (RFC-0985 §C2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAmendment {
    /// The complete replacement params.
    pub params: ChainParams,
    /// The epoch in which the amendment was accepted.
    pub proposed_at_epoch: u64,
    /// The epoch at which it becomes active.
    pub applies_at_epoch: u64,
    /// The proposal whose payload produced it.
    pub proposal_id: [u8; 32],
}

/// The descriptor fields [`MissionParams::from_descriptor`] reads
/// (RFC-0985 §C6.3 / RFC-0855 §2.2).
///
/// A mission descriptor implements this trait so its chain-narrowable fields
/// can be projected into [`MissionParams`] without the identity substrate
/// knowing the descriptor's full shape. A descriptor that carries no
/// retention policy returns `None` from [`Self::retention_policy`] and is
/// refused with [`MissionConfigError::MissingRetentionPolicy`].
pub trait MissionDescriptorFields {
    /// The retention policy the descriptor names, if any.
    fn retention_policy(&self) -> Option<EpochRetentionPolicyId>;
    /// The participant ceiling.
    fn max_participants(&self) -> u32;
    /// The lifetime in epochs.
    fn ttl_epochs(&self) -> u64;
    /// The governance model.
    fn governance_model(&self) -> GovernanceModelId;
}

impl MissionDescriptorFields for MissionDescriptorSettings {
    fn retention_policy(&self) -> Option<EpochRetentionPolicyId> {
        Some(self.retention_policy)
    }

    fn max_participants(&self) -> u32 {
        self.max_participants
    }

    fn ttl_epochs(&self) -> u64 {
        self.ttl_epochs
    }

    fn governance_model(&self) -> GovernanceModelId {
        GovernanceModelId(self.governance_model)
    }
}

/// A chain's active configuration plus its pending amendments (RFC-0985 §C3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainConfig {
    /// The configuration in force for the current epoch.
    pub active: ChainParams,
    /// Amendments awaiting their boundary, ascending by epoch, at most two.
    pub pending: Vec<PendingAmendment>,
}

/// The settings a mission fixes at creation (RFC-0985 §C6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionParams {
    /// The retention policy this mission runs. At or above the chain's floor.
    pub retention_policy: EpochRetentionPolicyId,
    /// The participant ceiling. At or below the chain's bound.
    pub max_participants: u32,
    /// The lifetime in epochs. At or below the chain's bound.
    pub ttl_epochs: u64,
    /// The governance model. One the chain permits.
    pub governance_model: GovernanceModelId,
}

impl MissionParams {
    /// Build a mission's narrowed settings from a mission descriptor
    /// (RFC-0985 §C6.3).
    ///
    /// Reads the retention policy, participant ceiling, lifetime and
    /// governance model from the descriptor.
    ///
    /// # Errors
    /// Returns [`MissionConfigError::MissingRetentionPolicy`] when the
    /// descriptor carries no retention policy.
    pub fn from_descriptor<D: MissionDescriptorFields + ?Sized>(
        descriptor: &D,
    ) -> Result<Self, MissionConfigError> {
        let retention_policy = descriptor
            .retention_policy()
            .ok_or(MissionConfigError::MissingRetentionPolicy)?;
        Ok(Self {
            retention_policy,
            max_participants: descriptor.max_participants(),
            ttl_epochs: descriptor.ttl_epochs(),
            governance_model: descriptor.governance_model(),
        })
    }

    /// Refuse any value that widens a chain-fixed bound (RFC-0985 §C6).
    ///
    /// This is a pure function of its six inputs: `MissionParams`,
    /// `MissionBounds`, the chain's `BindingRegime`, the chain's
    /// `retention_policy`, the `ChainId` and the `MissionId`. It does not read
    /// the retention-policy registry or any ambient chain state (RFC-0985
    /// §Determinism 4).
    ///
    /// Under `ChainFixed` the mission's `retention_policy` is a restatement of
    /// the chain's own and no strength-floor check runs; a disagreement is
    /// [`MissionConfigError::ChainFixedPolicyMismatch`] (§C6.4). Under
    /// `DocumentNamed` / `ScopeMapped` it is a real choice compared using
    /// canonical strengths; an extension id (unknown canonical strength, §C9)
    /// or a floor with no canonical strength is
    /// [`MissionConfigError::WidensRetentionFloor`].
    ///
    /// A `0` participant ceiling or lifetime on a bounded chain is a widening
    /// because RFC-0855 §2.2 reads `0` as unlimited / permanent. On an
    /// unrestricted chain (bound `0`) any value is permitted.
    ///
    /// # Errors
    /// Returns the first matching [`MissionConfigError`] in the order:
    /// policy/regime, participant bound, lifetime bound, governance model.
    pub fn validate_against(
        &self,
        bounds: &MissionBounds,
        regime: BindingRegime,
        chain_retention_policy: EpochRetentionPolicyId,
        chain: ChainId,
        mission: MissionId,
    ) -> Result<(), MissionConfigError> {
        match regime {
            BindingRegime::ChainFixed => {
                if self.retention_policy != chain_retention_policy {
                    return Err(MissionConfigError::ChainFixedPolicyMismatch { chain, mission });
                }
            }
            BindingRegime::DocumentNamed | BindingRegime::ScopeMapped => {
                let mission_strength = canonical_strength(self.retention_policy)
                    .ok_or(MissionConfigError::WidensRetentionFloor)?;
                // `bounds` come from validated chain configuration, so its
                // floor is expected to carry a canonical strength; an
                // un-evaluable floor still fails closed.
                let floor_strength = canonical_strength(bounds.min_retention_policy)
                    .ok_or(MissionConfigError::WidensRetentionFloor)?;
                if mission_strength < floor_strength {
                    return Err(MissionConfigError::WidensRetentionFloor);
                }
            }
        }

        if bounds.max_participants != 0
            && (self.max_participants == 0 || self.max_participants > bounds.max_participants)
        {
            return Err(MissionConfigError::WidensParticipantBound);
        }
        if bounds.max_ttl_epochs != 0
            && (self.ttl_epochs == 0 || self.ttl_epochs > bounds.max_ttl_epochs)
        {
            return Err(MissionConfigError::WidensLifetime);
        }
        if !bounds
            .permitted_governance_models
            .contains(&self.governance_model)
        {
            return Err(MissionConfigError::GovernanceModelNotPermitted);
        }
        Ok(())
    }
}

/// Why a mission's settings were refused (RFC-0985 §C5/C6).
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum MissionConfigError {
    /// The mission's policy is weaker than the chain's floor.
    #[error("mission retention policy is weaker than the chain floor")]
    WidensRetentionFloor,
    /// The mission's participant ceiling exceeds the chain's bound.
    #[error("mission participant ceiling widens the chain bound")]
    WidensParticipantBound,
    /// The mission's lifetime exceeds the chain's bound.
    #[error("mission lifetime widens the chain bound")]
    WidensLifetime,
    /// The mission's governance model is not one the chain permits.
    #[error("mission governance model is not permitted by the chain")]
    GovernanceModelNotPermitted,
    /// The mission descriptor carries no retention policy.
    #[error("mission descriptor carries no retention policy")]
    MissingRetentionPolicy,
    /// Under `ChainFixed`, the mission's `retention_policy` is not the chain's
    /// own. A mismatch, not a widening: there is no choice to make (§C6.4).
    #[error("mission retention policy differs from the chain's fixed policy (chain {chain})")]
    ChainFixedPolicyMismatch {
        /// The chain whose fixed policy was restated incorrectly.
        chain: ChainId,
        /// The mission being validated.
        mission: MissionId,
    },
}

/// Which applier handles a payload body (RFC-0985 §C4).
///
/// A `u16` newtype, following `octo-scope::ScopeKind` and RFC-0984's
/// `EpochRetentionPolicyId`: canonical `0x0001..=0x0004`, reserved
/// `0x0005..=0x00FF`, extension `0x0100..=0xFFFF`. Defined here because
/// [`ChainConfigError::UnknownPayloadKind`] names it and the identity
/// substrate sits below the governance crates; `octo-governance-core`
/// re-exports this type so there is one definition, not two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PayloadKind(pub u16);

impl PayloadKind {
    /// Replace a chain's params.
    pub const CHAIN_PARAMS: Self = Self(0x0001);
    /// First allocated extension slot.
    pub const FIRST_EXTENSION: u16 = 0x0100;
}

impl std::fmt::Display for PayloadKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "0x{:04x}", self.0)
    }
}

/// What a proposal decides (RFC-0985 §C4).
///
/// A typed discriminator plus opaque bytes, so a new kind is a registration
/// rather than a central enum edit. Re-exported by `octo-governance-core`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProposalPayload {
    /// Which applier handles `body`.
    pub kind: PayloadKind,
    /// The payload, DCS-encoded, interpreted only by the registered applier.
    pub body: Vec<u8>,
}

/// Why a params amendment write or boundary read was refused (RFC-0985 §C2).
///
/// The RFC's §C2 enumeration has eleven variants. [`Self::EpochRegression`] is
/// the twelfth, added by this implementation as the distinct refusal for
/// §C3.1.1's high-water fence: a regression is neither an unconfigured chain
/// nor a pending conflict, and the RFC requires the boundary to refuse rather
/// than rewind. It reuses no unrelated variant.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ChainConfigError {
    /// No genesis record binds this chain.
    #[error("chain {chain} is unconfigured: no genesis record binds it")]
    UnconfiguredChain {
        /// The chain whose configuration was requested.
        chain: ChainId,
    },
    /// The caller's authority does not match the stored one.
    #[error("caller authority does not match the amendment authority fixed at genesis")]
    InvalidAuthority,
    /// The proof did not verify against the authority's root key.
    #[error("amendment proof did not verify against the authority's root key")]
    ProofRejected,
    /// The replacement value failed `validate`.
    #[error("replacement params failed validation: {0}")]
    Invalid(ParamsViolation),
    /// The proposal identity does not cover this payload.
    #[error("the proposal identity does not cover this payload")]
    PayloadNotCovered,
    /// No proposal in `Approved` state carries this payload.
    #[error("no proposal in Approved state carries this payload")]
    NoApprovedProposal,
    /// The proposal names a different chain than the one being amended.
    #[error("the proposal names a different chain than the one being amended")]
    ChainMismatch,
    /// A `PayloadKind::CHAIN_PARAMS` proposal body is not the canonical
    /// `ChainParams` DCS encoding (RFC-0985 §C2.4).
    #[error("payload body for kind {kind} is not the canonical encoding")]
    InvalidPayloadBody {
        /// The payload kind whose body did not decode canonically.
        kind: PayloadKind,
    },
    /// A pending amendment already exists for `epoch`, or the pending list
    /// already holds its two-entry bound (RFC-0985 §C3.2).
    #[error("pending amendment conflict at epoch {epoch}")]
    AmendmentConflict {
        /// The epoch the refused amendment asked for (or the epoch already
        /// occupied when the two-entry bound is full).
        epoch: u64,
    },
    /// The requested epoch is not at least `proposed_at_epoch + delay`.
    #[error("amendment requested at epoch {requested}, before the earliest boundary {earliest}")]
    DelayNotElapsed {
        /// The earliest epoch the active amendment delay permits.
        earliest: u64,
        /// The epoch the amendment asked for.
        requested: u64,
    },
    /// The payload names a kind with no registered applier (RFC-0985 §C5.1).
    #[error("no applier is registered for payload kind {kind}")]
    UnknownPayloadKind {
        /// The unregistered payload kind.
        kind: PayloadKind,
    },
    /// The observed epoch regressed below the highest epoch already resolved
    /// (RFC-0985 §C3.1.1). The boundary refuses rather than rewinding or
    /// re-applying a pruned amendment.
    #[error("observed epoch {observed} regressed below the high-water epoch {highest}")]
    EpochRegression {
        /// The epoch the read observed.
        observed: u64,
        /// The highest epoch this chain's configuration was already resolved at.
        highest: u64,
    },
}

/// Why a DCS-encoded `ChainParams` body was refused by
/// [`decode_chain_params_dcs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum ParamsDecodeError {
    /// The bytes do not follow the pinned §C4.1.3.2 field layout.
    #[error("malformed ChainParams DCS encoding")]
    Malformed,
    /// The bytes decode to a `ChainParams` whose canonical re-encoding differs
    /// (for example an out-of-order or duplicated scope entry).
    #[error("non-canonical ChainParams DCS encoding")]
    NonCanonical,
}

struct DcsCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> DcsCursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let slice = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Option<u64> {
        let b = self.take(8)?;
        Some(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn expect_field(&mut self, expected: u32) -> Result<(), ParamsDecodeError> {
        match self.u32() {
            Some(id) if id == expected => Ok(()),
            _ => Err(ParamsDecodeError::Malformed),
        }
    }
}

/// Decode a [`ChainParams`] from the DCS encoding
/// [`encode_chain_params_dcs`] produces (RFC-0985 §C2.4, §C4.1.3.2).
///
/// The `PayloadKind::CHAIN_PARAMS` proposal body MUST be exactly the canonical
/// `encode_chain_params_dcs` encoding (RFC-0985 §C2.4); a body that does not
/// decode canonically is refused with
/// [`ChainConfigError::InvalidPayloadBody`]. The decoder is strict: every pinned
/// field id is checked, the input must be consumed exactly, and the decoded
/// value must re-encode byte-for-byte (rejecting non-canonical inputs such as
/// duplicate or out-of-order scope entries).
///
/// # Errors
/// [`ParamsDecodeError::Malformed`] on a bad field id, short input, trailing
/// bytes or an invalid enum tag; [`ParamsDecodeError::NonCanonical`] when the
/// canonical re-encoding differs from the supplied bytes.
pub fn decode_chain_params_dcs(bytes: &[u8]) -> Result<ChainParams, ParamsDecodeError> {
    let malformed = || ParamsDecodeError::Malformed;
    let mut c = DcsCursor { bytes, pos: 0 };

    c.expect_field(1)?;
    let retention_regime = match c.u8().ok_or_else(malformed)? {
        1 => BindingRegime::ChainFixed,
        2 => BindingRegime::DocumentNamed,
        3 => BindingRegime::ScopeMapped,
        _ => return Err(ParamsDecodeError::Malformed),
    };

    c.expect_field(2)?;
    let retention_policy = EpochRetentionPolicyId(c.u16().ok_or_else(malformed)?);

    c.expect_field(3)?;
    let entry_count = c.u32().ok_or_else(malformed)?;
    let mut retention_scope_policy = BTreeMap::new();
    for _ in 0..entry_count {
        c.expect_field(1)?; // ScopePolicyEntry.scope
        c.expect_field(1)?; // ScopeId.kind
        let kind = ScopeKind(c.u16().ok_or_else(malformed)?);
        c.expect_field(2)?; // ScopeId.subject
        let subject_len = c.u32().ok_or_else(malformed)?;
        if subject_len != 32 {
            return Err(ParamsDecodeError::Malformed);
        }
        let subject_bytes = c.take(32).ok_or_else(malformed)?;
        let mut subject = [0u8; 32];
        subject.copy_from_slice(subject_bytes);
        c.expect_field(2)?; // ScopePolicyEntry.policy
        let policy = EpochRetentionPolicyId(c.u16().ok_or_else(malformed)?);
        if retention_scope_policy
            .insert(ScopeId::new(kind, subject), policy)
            .is_some()
        {
            return Err(ParamsDecodeError::Malformed);
        }
    }

    c.expect_field(4)?;
    let governance_model = GovernanceModelId(c.u16().ok_or_else(malformed)?);
    c.expect_field(5)?;
    let blocks_per_epoch = c.u64().ok_or_else(malformed)?;
    c.expect_field(6)?;
    let epoch_length_ms = c.u64().ok_or_else(malformed)?;
    c.expect_field(7)?;
    let amendment_delay_epochs = c.u64().ok_or_else(malformed)?;

    c.expect_field(8)?;
    c.expect_field(1)?;
    let min_retention_policy = EpochRetentionPolicyId(c.u16().ok_or_else(malformed)?);
    c.expect_field(2)?;
    let max_participants = c.u32().ok_or_else(malformed)?;
    c.expect_field(3)?;
    let max_ttl_epochs = c.u64().ok_or_else(malformed)?;
    c.expect_field(4)?;
    let model_count = c.u32().ok_or_else(malformed)?;
    let mut permitted_governance_models = Vec::with_capacity(model_count.min(1024) as usize);
    for _ in 0..model_count {
        permitted_governance_models.push(GovernanceModelId(c.u16().ok_or_else(malformed)?));
    }

    if c.pos != bytes.len() {
        return Err(ParamsDecodeError::Malformed);
    }

    let params = ChainParams {
        retention_regime,
        retention_policy,
        retention_scope_policy,
        governance_model,
        blocks_per_epoch,
        epoch_length_ms,
        amendment_delay_epochs,
        mission_bounds: MissionBounds {
            min_retention_policy,
            max_participants,
            max_ttl_epochs,
            permitted_governance_models,
        },
    };
    if encode_chain_params_dcs(&params) != bytes {
        return Err(ParamsDecodeError::NonCanonical);
    }
    Ok(params)
}

/// BLAKE3 domain for the amendment context (RFC-0985 §C2.1).
pub const CHAIN_PARAMS_AMENDMENT_DOMAIN: &[u8] = b"cipherocto/chain-params-amendment/v1";

/// The purpose a params-amendment proof is made for (RFC-0985 §C2.1).
#[must_use]
pub fn chain_params_amendment_purpose() -> ProofPurpose {
    ProofPurpose::derive("chain-params-amendment/v1")
}

fn dcs_bytes(data: &[u8]) -> Vec<u8> {
    dcs_serialize_bytes(data).unwrap_or_default()
}

fn dcs_string(s: &str) -> Vec<u8> {
    dcs_serialize_string(s).unwrap_or_default()
}

fn dcs_struct(fields: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    let borrowed: Vec<(u32, &[u8])> = fields
        .iter()
        .map(|(id, value)| (*id, value.as_slice()))
        .collect();
    dcs_serialize_struct(&borrowed).unwrap_or_default()
}

/// Encode a [`MissionBounds`] per RFC-0985 §C4.1.3.3.
///
/// Field ids: `1` `min_retention_policy` (u16 BE raw), `2` `max_participants`
/// (u32 BE), `3` `max_ttl_epochs` (u64 BE), `4` `permitted_governance_models`
/// (DVEC: `u32_be(count)` then one u16 BE per element, order preserved).
#[must_use]
pub fn encode_mission_bounds_dcs(bounds: &MissionBounds) -> Vec<u8> {
    let min_policy = bounds.min_retention_policy.0.to_be_bytes().to_vec();
    let max_participants = bounds.max_participants.to_be_bytes().to_vec();
    let max_ttl = bounds.max_ttl_epochs.to_be_bytes().to_vec();
    let count = u32::try_from(bounds.permitted_governance_models.len()).unwrap_or(u32::MAX);
    let mut models = dcs_serialize_u32(count);
    for model in &bounds.permitted_governance_models {
        models.extend_from_slice(&model.0.to_be_bytes());
    }
    dcs_struct(vec![
        (1, min_policy),
        (2, max_participants),
        (3, max_ttl),
        (4, models),
    ])
}

/// Encode a [`ScopeId`] per RFC-0985 §C4.1.3.2.1.
///
/// Field ids: `1` `kind` (u16 BE raw), `2` `subject` (BYTES:
/// `u32_be(32)` then the 32 bytes).
#[must_use]
pub fn encode_scope_id_dcs(scope: &ScopeId) -> Vec<u8> {
    let kind = scope.kind.0.to_be_bytes().to_vec();
    let subject = dcs_bytes(&scope.subject);
    dcs_struct(vec![(1, kind), (2, subject)])
}

/// Encode a [`ChainParams`] per RFC-0985 §C4.1.3.2.
///
/// Field ids `1..=8`:
/// `1` `retention_regime` (enum tag, 1 byte, empty payload),
/// `2` `retention_policy` (u16 BE raw),
/// `3` `retention_scope_policy` (DVEC of `ScopePolicyEntry` structs sorted
/// ascending lexicographically by encoded `ScopeId` bytes),
/// `4` `governance_model` (u16 BE raw),
/// `5` `blocks_per_epoch` (u64 BE raw),
/// `6` `epoch_length_ms` (u64 BE raw),
/// `7` `amendment_delay_epochs` (u64 BE raw),
/// `8` `mission_bounds` ([`encode_mission_bounds_dcs`]).
#[must_use]
pub fn encode_chain_params_dcs(params: &ChainParams) -> Vec<u8> {
    let regime = dcs_serialize_enum(params.retention_regime as u8, &[]);
    let retention_policy = params.retention_policy.0.to_be_bytes().to_vec();

    // DCS has no map type, so retention_scope_policy is a DVEC of
    // ScopePolicyEntry structs sorted ascending by encoded ScopeId bytes.
    let mut entries: Vec<(Vec<u8>, Vec<u8>)> = params
        .retention_scope_policy
        .iter()
        .map(|(scope, policy)| {
            let scope_bytes = encode_scope_id_dcs(scope);
            let policy_bytes = policy.0.to_be_bytes().to_vec();
            let entry = dcs_struct(vec![(1, scope_bytes.clone()), (2, policy_bytes)]);
            (scope_bytes, entry)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let count = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    let mut scope_policy = dcs_serialize_u32(count);
    for (_, entry) in entries {
        scope_policy.extend_from_slice(&entry);
    }

    let governance_model = params.governance_model.0.to_be_bytes().to_vec();
    let blocks_per_epoch = dcs_serialize_u64(params.blocks_per_epoch);
    let epoch_length_ms = dcs_serialize_u64(params.epoch_length_ms);
    let amendment_delay_epochs = dcs_serialize_u64(params.amendment_delay_epochs);
    let mission_bounds = encode_mission_bounds_dcs(&params.mission_bounds);

    dcs_struct(vec![
        (1, regime),
        (2, retention_policy),
        (3, scope_policy),
        (4, governance_model),
        (5, blocks_per_epoch),
        (6, epoch_length_ms),
        (7, amendment_delay_epochs),
        (8, mission_bounds),
    ])
}

/// Build the amendment proof context per RFC-0985 §C2.2.
///
/// `request_context(CHAIN_PARAMS_AMENDMENT_DOMAIN, dcs(struct { chain_id,
/// proposal_id, params }))`, where the struct's field ids are `1` `chain_id`
/// (STRING), `2` `proposal_id` (BYTES), `3` `params`
/// ([`encode_chain_params_dcs`]).
#[must_use]
pub fn amendment_context(
    chain_id: &ChainId,
    proposal_id: &[u8; 32],
    params: &ChainParams,
) -> ProofContext {
    let chain_id_bytes = dcs_string(chain_id.as_str());
    let proposal_bytes = dcs_bytes(proposal_id);
    let params_bytes = encode_chain_params_dcs(params);
    let body = dcs_struct(vec![
        (1, chain_id_bytes),
        (2, proposal_bytes),
        (3, params_bytes),
    ]);
    request_context(CHAIN_PARAMS_AMENDMENT_DOMAIN, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::retention::EpochRetentionPolicyRegistry;

    #[test]
    fn chain_id_new_accepts_valid_literal() {
        let c = ChainId::new("cipherocto-mainnet").unwrap();
        assert_eq!(c.as_str(), "cipherocto-mainnet");
    }

    #[test]
    fn chain_id_new_rejects_empty() {
        assert_eq!(ChainId::new("").unwrap_err(), ChainNamespaceError::Empty);
    }

    #[test]
    fn chain_id_new_rejects_too_long() {
        let s = "a".repeat(MAX_NAMESPACE_LEN + 1);
        let err = ChainId::new(s.clone()).unwrap_err();
        assert_eq!(
            err,
            ChainNamespaceError::TooLong {
                len: MAX_NAMESPACE_LEN + 1,
                max: MAX_NAMESPACE_LEN
            }
        );
    }

    #[test]
    fn chain_id_new_rejects_control_char() {
        let err = ChainId::new("cipherocto\u{0000}mainnet").unwrap_err();
        assert!(matches!(err, ChainNamespaceError::ControlChar('\0')));
    }

    #[test]
    fn chain_id_new_unchecked_skips_validation() {
        // Empty literal: validation would reject, but `new_unchecked`
        // produces a `ChainId` verbatim (v1.3 escape hatch).
        let c = ChainId::new_unchecked("");
        assert_eq!(c.as_str(), "");
        // But `namespace()` re-validates and rejects.
        assert!(matches!(c.namespace(), Err(ChainNamespaceError::Empty)));
    }

    #[test]
    fn default_is_mainnet() {
        let c: ChainId = Default::default();
        assert_eq!(c.as_str(), CIPHEROCTO_MAINNET);
    }

    #[test]
    fn mainnet_namespace_resolves_to_rfc_variant() {
        let c = ChainId::new(CIPHEROCTO_MAINNET).unwrap();
        let ns = c.namespace().unwrap();
        assert_eq!(ns.variant(), NamespaceVariant::Rfc);
        assert_eq!(ns.tag(), &CIPHEROCTO_MAINNET_TAG);
        assert_eq!(ns.length(), CIPHEROCTO_MAINNET.len() as u8);
    }

    #[test]
    fn testnet_namespace_resolves_to_rfc_variant() {
        let c = ChainId::new(CIPHEROCTO_TESTNET).unwrap();
        let ns = c.namespace().unwrap();
        assert_eq!(ns.variant(), NamespaceVariant::Rfc);
        assert_eq!(ns.tag(), &CIPHEROCTO_TESTNET_TAG);
        assert_eq!(ns.length(), CIPHEROCTO_TESTNET.len() as u8);
        assert_ne!(ns.tag(), &CIPHEROCTO_MAINNET_TAG);
    }

    #[test]
    fn partner_namespace_resolves_to_user_variant() {
        let c = ChainId::new("partner-mainnet").unwrap();
        let ns = c.namespace().unwrap();
        assert_eq!(ns.variant(), NamespaceVariant::User);
        // Length is preserved (the disambiguator).
        assert_eq!(ns.length(), "partner-mainnet".len() as u8);
    }

    #[test]
    fn canonical_bytes_round_trip() {
        let c = ChainId::new(CIPHEROCTO_MAINNET).unwrap();
        let ns = c.namespace().unwrap();
        let bytes = ns.canonical_bytes();
        let back = ChainNamespace::from_canonical_bytes(&bytes).unwrap();
        assert_eq!(back, ns);
    }

    #[test]
    fn from_canonical_bytes_rejects_reserved_variant() {
        // Variant byte 0x00 = Reserved; 0x03+ also reserved.
        let mut bytes = [0u8; 17];
        bytes[0] = 0x00;
        assert_eq!(
            ChainNamespace::from_canonical_bytes(&bytes).unwrap_err(),
            ChainNamespaceError::ReservedVariant(0x00)
        );
        bytes[0] = 0x03;
        assert_eq!(
            ChainNamespace::from_canonical_bytes(&bytes).unwrap_err(),
            ChainNamespaceError::ReservedVariant(0x03)
        );
    }

    #[test]
    fn distinct_literals_produce_distinct_tags() {
        let c1 = ChainId::new("cipherocto-mainnet").unwrap();
        let c2 = ChainId::new("partner-mainnet").unwrap();
        assert_ne!(
            c1.namespace().unwrap().tag(),
            c2.namespace().unwrap().tag(),
            "distinct literals must produce distinct BLAKE3 tags"
        );
    }

    #[test]
    fn precomputed_mainnet_tag_matches_live_compute() {
        // Regression guard: if CHAIN_NAMESPACE_BINDING_DOMAIN ever
        // changes, this test fires BEFORE the precomputed constant
        // gets out of sync with the live derivation.
        let live = compute_namespace_tag(CIPHEROCTO_MAINNET);
        assert_eq!(
            live, CIPHEROCTO_MAINNET_TAG,
            "CIPHEROCTO_MAINNET_TAG out of sync with live BLAKE3 derivation"
        );
    }

    #[test]
    fn precomputed_testnet_tag_matches_live_compute() {
        let live = compute_namespace_tag(CIPHEROCTO_TESTNET);
        assert_eq!(
            live, CIPHEROCTO_TESTNET_TAG,
            "CIPHEROCTO_TESTNET_TAG out of sync with live BLAKE3 derivation"
        );
    }

    #[test]
    fn error_display_messages_are_nonempty() {
        // Sanity: every variant produces a non-empty `Display` so
        // operator observability is preserved.
        for err in [
            ChainNamespaceError::Empty,
            ChainNamespaceError::TooLong { len: 70, max: 64 },
            ChainNamespaceError::ControlChar('\n'),
            ChainNamespaceError::ReservedVariant(0x03),
        ] {
            assert!(!err.to_string().is_empty());
        }
    }

    #[test]
    fn namespace_variant_byte_round_trip() {
        assert_eq!(NamespaceVariant::Rfc.as_byte(), 0x01);
        assert_eq!(NamespaceVariant::User.as_byte(), 0x02);
        assert_eq!(NamespaceVariant::Reserved.as_byte(), 0x00);
    }

    // -- RFC-0985 §C1 ChainParams validation ---------------------------------

    fn snapshot() -> EpochRetentionPolicySnapshot {
        EpochRetentionPolicySnapshot::of(&EpochRetentionPolicyRegistry::new())
    }

    fn authority() -> AmendmentAuthority {
        AmendmentAuthority {
            authority_did: "did:octo:test-authority".to_string(),
            governance_model: GovernanceModelId::DAO,
        }
    }

    fn valid_params() -> ChainParams {
        ChainParams {
            retention_regime: BindingRegime::DocumentNamed,
            retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            retention_scope_policy: BTreeMap::new(),
            governance_model: GovernanceModelId::DAO,
            blocks_per_epoch: 10,
            epoch_length_ms: 5_000,
            amendment_delay_epochs: 2,
            mission_bounds: MissionBounds {
                min_retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                max_participants: 100,
                max_ttl_epochs: 50,
                permitted_governance_models: vec![GovernanceModelId::DAO],
            },
        }
    }

    fn validate<'a>(
        params: &ChainParams,
        genesis_epoch: u64,
        authority: &'a AmendmentAuthority,
        snapshot: &'a EpochRetentionPolicySnapshot,
    ) -> Result<(), ParamsViolation> {
        let ctx = ParamsValidationContext {
            genesis_epoch,
            authority,
            retention_registry: snapshot,
        };
        params.validate(&ctx)
    }

    #[test]
    fn chain_params_valid_baseline() {
        let snap = snapshot();
        let auth = authority();
        assert_eq!(validate(&valid_params(), 1, &auth, &snap), Ok(()));
    }

    #[test]
    fn chain_params_rejects_reserved_epoch() {
        let snap = snapshot();
        let auth = authority();
        assert_eq!(
            validate(
                &valid_params(),
                octo_time::epoch::RESERVED_EPOCH,
                &auth,
                &snap
            ),
            Err(ParamsViolation::ReservedEpoch)
        );
    }

    #[test]
    fn chain_params_rejects_zero_blocks_per_epoch() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.blocks_per_epoch = 0;
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::ZeroBlocksPerEpoch)
        );
    }

    #[test]
    fn chain_params_rejects_zero_epoch_length() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.epoch_length_ms = 0;
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::ZeroEpochLength)
        );
    }

    #[test]
    fn chain_params_rejects_zero_amendment_delay() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.amendment_delay_epochs = 0;
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::ZeroAmendmentDelay)
        );
    }

    #[test]
    fn chain_params_rejects_reserved_chain_policy() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.retention_policy = EpochRetentionPolicyId(0x0005);
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedId)
        );
    }

    #[test]
    fn chain_params_rejects_extension_chain_policy() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.retention_policy = EpochRetentionPolicyId(0x0100);
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::ChainPolicyNotCanonical)
        );
    }

    #[test]
    fn chain_params_rejects_unregistered_canonical_chain_policy() {
        // Fail closed: a canonical id the frozen snapshot does not hold has
        // no evaluable strength.
        let reg = EpochRetentionPolicyRegistry::empty();
        let snap = EpochRetentionPolicySnapshot::of(&reg);
        let auth = authority();
        assert_eq!(
            validate(&valid_params(), 1, &auth, &snap),
            Err(ParamsViolation::ChainPolicyNotCanonical)
        );
    }

    #[test]
    fn chain_params_rejects_reserved_mission_min() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.mission_bounds.min_retention_policy = EpochRetentionPolicyId(0x0005);
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedId)
        );
    }

    #[test]
    fn chain_params_rejects_extension_mission_min() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.mission_bounds.min_retention_policy = EpochRetentionPolicyId(0x0100);
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::MissionBoundBelowFloor)
        );
    }

    #[test]
    fn chain_params_rejects_weaker_mission_min() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.mission_bounds.min_retention_policy = EpochRetentionPolicyId::METHOD_SET_ONLY;
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::MissionBoundBelowFloor)
        );
    }

    #[test]
    fn chain_params_rejects_unregistered_canonical_mission_min() {
        use std::sync::Arc;

        use crate::retention::DocumentHighWater;

        let reg = EpochRetentionPolicyRegistry::empty();
        reg.register(Arc::new(DocumentHighWater)).unwrap();
        let snap = EpochRetentionPolicySnapshot::of(&reg);
        let auth = authority();
        let mut p = valid_params();
        p.mission_bounds.min_retention_policy = EpochRetentionPolicyId::APPEND_ONLY_LEDGER;
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::MissionBoundBelowFloor)
        );
    }

    #[test]
    fn chain_params_rejects_reserved_scope_policy_and_accepts_extension() {
        let snap = snapshot();
        let auth = authority();
        let scope = ScopeId::new(ScopeKind::IDENTITY, [0x11; 32]);

        let mut reserved = valid_params();
        reserved
            .retention_scope_policy
            .insert(scope, EpochRetentionPolicyId(0x0005));
        assert_eq!(
            validate(&reserved, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedId)
        );

        let mut extension = valid_params();
        extension
            .retention_scope_policy
            .insert(scope, EpochRetentionPolicyId(0x0100));
        assert_eq!(validate(&extension, 1, &auth, &snap), Ok(()));
    }

    #[test]
    fn chain_params_rejects_reserved_governance_model_and_permitted_entry() {
        let snap = snapshot();
        let auth = authority();

        let mut reserved_model = valid_params();
        reserved_model.governance_model = GovernanceModelId(0x0006);
        reserved_model.mission_bounds.permitted_governance_models = vec![GovernanceModelId(0x0006)];
        assert_eq!(
            validate(&reserved_model, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedId)
        );

        let mut reserved_permitted = valid_params();
        reserved_permitted
            .mission_bounds
            .permitted_governance_models
            .push(GovernanceModelId(0x0006));
        assert_eq!(
            validate(&reserved_permitted, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedId)
        );
    }

    #[test]
    fn chain_params_rejects_empty_or_missing_permitted_model() {
        let snap = snapshot();
        let auth = authority();

        let mut empty = valid_params();
        empty.mission_bounds.permitted_governance_models = vec![];
        assert_eq!(
            validate(&empty, 1, &auth, &snap),
            Err(ParamsViolation::GovernanceModelNotPermitted)
        );

        let mut missing = valid_params();
        missing.mission_bounds.permitted_governance_models = vec![GovernanceModelId::CENTRALIZED];
        assert_eq!(
            validate(&missing, 1, &auth, &snap),
            Err(ParamsViolation::GovernanceModelNotPermitted)
        );
    }

    #[test]
    fn chain_params_rejects_authority_model_mismatch() {
        let snap = snapshot();
        let auth = AmendmentAuthority {
            authority_did: "did:octo:test-authority".to_string(),
            governance_model: GovernanceModelId::CENTRALIZED,
        };
        assert_eq!(
            validate(&valid_params(), 1, &auth, &snap),
            Err(ParamsViolation::AuthorityModelMismatch)
        );
    }

    #[test]
    fn chain_params_rejects_non_identity_scope_key() {
        let snap = snapshot();
        let auth = authority();
        let mut p = valid_params();
        p.retention_scope_policy.insert(
            ScopeId::new(ScopeKind::SHARD, [0x11; 32]),
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        );
        assert_eq!(
            validate(&p, 1, &auth, &snap),
            Err(ParamsViolation::UnallocatedScopeKind)
        );
    }

    #[test]
    fn chain_genesis_validate_uses_genesis_epoch_and_authority() {
        let snap = snapshot();
        let auth = authority();
        let genesis = ChainGenesis {
            chain_id: ChainId::new("cipherocto-mainnet").unwrap(),
            genesis_epoch: 1,
            params: valid_params(),
            amendment_authority: auth.clone(),
        };
        assert_eq!(genesis.validate(&snap), Ok(()));

        let mut reserved = genesis.clone();
        reserved.genesis_epoch = octo_time::epoch::RESERVED_EPOCH;
        assert_eq!(
            reserved.validate(&snap),
            Err(ParamsViolation::ReservedEpoch)
        );

        let mut mismatched = genesis;
        mismatched.params.governance_model = GovernanceModelId::DAO;
        mismatched.amendment_authority.governance_model = GovernanceModelId::CENTRALIZED;
        assert_eq!(
            mismatched.validate(&snap),
            Err(ParamsViolation::AuthorityModelMismatch)
        );
    }

    // -- RFC-0985 §C6 MissionParams narrowing --------------------------------

    fn test_chain_id() -> ChainId {
        ChainId::new("cipherocto-mainnet").unwrap()
    }

    fn test_mission_id() -> MissionId {
        MissionId::new(
            1,
            &[0x01; 32],
            1,
            &[0x02; 32],
            1,
            &MissionDescriptorSettings::new(
                0x0001,
                0x0002,
                0x0001,
                10,
                2,
                100,
                0,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            ),
        )
    }

    fn test_bounds() -> MissionBounds {
        MissionBounds {
            min_retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            max_participants: 10,
            max_ttl_epochs: 100,
            permitted_governance_models: vec![GovernanceModelId::DAO],
        }
    }

    fn valid_mission() -> MissionParams {
        MissionParams {
            retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            max_participants: 10,
            ttl_epochs: 100,
            governance_model: GovernanceModelId::DAO,
        }
    }

    #[test]
    fn mission_params_from_descriptor_reads_all_four_fields() {
        let descriptor = MissionDescriptorSettings::new(
            0x0001,
            GovernanceModelId::FEDERATED.0,
            0x0001,
            25,
            3,
            42,
            0x0004,
            EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
        );
        let params = MissionParams::from_descriptor(&descriptor).unwrap();
        assert_eq!(
            params,
            MissionParams {
                retention_policy: EpochRetentionPolicyId::APPEND_ONLY_LEDGER,
                max_participants: 25,
                ttl_epochs: 42,
                governance_model: GovernanceModelId::FEDERATED,
            }
        );
    }

    struct PolylessDescriptor;

    impl MissionDescriptorFields for PolylessDescriptor {
        fn retention_policy(&self) -> Option<EpochRetentionPolicyId> {
            None
        }
        fn max_participants(&self) -> u32 {
            10
        }
        fn ttl_epochs(&self) -> u64 {
            100
        }
        fn governance_model(&self) -> GovernanceModelId {
            GovernanceModelId::DAO
        }
    }

    #[test]
    fn mission_params_from_descriptor_refuses_missing_retention_policy() {
        assert_eq!(
            MissionParams::from_descriptor(&PolylessDescriptor),
            Err(MissionConfigError::MissingRetentionPolicy)
        );
    }

    #[test]
    fn mission_valid_baseline_under_both_choosing_regimes() {
        let bounds = test_bounds();
        for regime in [BindingRegime::DocumentNamed, BindingRegime::ScopeMapped] {
            assert_eq!(
                valid_mission().validate_against(
                    &bounds,
                    regime,
                    EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                    test_chain_id(),
                    test_mission_id(),
                ),
                Ok(())
            );
        }
    }

    #[test]
    fn mission_widens_retention_floor_by_strength() {
        let bounds = test_bounds();
        let mut mission = valid_mission();
        mission.retention_policy = EpochRetentionPolicyId::METHOD_SET_ONLY;
        assert_eq!(
            mission.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensRetentionFloor)
        );
    }

    #[test]
    fn mission_extension_policy_unknown_strength_under_choosing_regimes() {
        let bounds = test_bounds();
        let mut mission = valid_mission();
        mission.retention_policy = EpochRetentionPolicyId(0x0100);
        for regime in [BindingRegime::DocumentNamed, BindingRegime::ScopeMapped] {
            assert_eq!(
                mission.validate_against(
                    &bounds,
                    regime,
                    EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                    test_chain_id(),
                    test_mission_id(),
                ),
                Err(MissionConfigError::WidensRetentionFloor)
            );
        }
    }

    #[test]
    fn mission_extension_floor_strength_unknown_fails_closed() {
        let mut bounds = test_bounds();
        bounds.min_retention_policy = EpochRetentionPolicyId(0x0100);
        assert_eq!(
            valid_mission().validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensRetentionFloor)
        );
    }

    #[test]
    fn mission_zero_widens_bounded_chain() {
        let bounds = test_bounds();

        let mut participants = valid_mission();
        participants.max_participants = 0;
        assert_eq!(
            participants.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensParticipantBound)
        );

        let mut lifetime = valid_mission();
        lifetime.ttl_epochs = 0;
        assert_eq!(
            lifetime.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensLifetime)
        );
    }

    #[test]
    fn mission_above_bounds_is_refused() {
        let bounds = test_bounds();

        let mut participants = valid_mission();
        participants.max_participants = 11;
        assert_eq!(
            participants.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensParticipantBound)
        );

        let mut lifetime = valid_mission();
        lifetime.ttl_epochs = 101;
        assert_eq!(
            lifetime.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensLifetime)
        );
    }

    #[test]
    fn mission_unrestricted_chain_permits_zero() {
        let bounds = MissionBounds {
            min_retention_policy: EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
            max_participants: 0,
            max_ttl_epochs: 0,
            permitted_governance_models: vec![GovernanceModelId::DAO],
        };
        let mut mission = valid_mission();
        mission.max_participants = 0;
        mission.ttl_epochs = 0;
        assert_eq!(
            mission.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Ok(())
        );
    }

    #[test]
    fn mission_chain_fixed_restates_chain_policy() {
        let bounds = test_bounds();
        let chain = test_chain_id();
        let mission = test_mission_id();

        let mut mismatched = valid_mission();
        mismatched.retention_policy = EpochRetentionPolicyId::METHOD_SET_ONLY;
        assert_eq!(
            mismatched.validate_against(
                &bounds,
                BindingRegime::ChainFixed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                chain.clone(),
                mission,
            ),
            Err(MissionConfigError::ChainFixedPolicyMismatch {
                chain: chain.clone(),
                mission,
            })
        );

        // Under ChainFixed there is no strength-floor check: a restatement of
        // the chain's own policy passes regardless of the bounds floor.
        let mut restated = valid_mission();
        restated.retention_policy = EpochRetentionPolicyId::METHOD_SET_ONLY;
        assert_eq!(
            restated.validate_against(
                &bounds,
                BindingRegime::ChainFixed,
                EpochRetentionPolicyId::METHOD_SET_ONLY,
                chain,
                mission,
            ),
            Ok(())
        );
    }

    #[test]
    fn mission_governance_model_not_permitted() {
        let bounds = test_bounds();
        let mut mission = valid_mission();
        mission.governance_model = GovernanceModelId::CENTRALIZED;
        assert_eq!(
            mission.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::GovernanceModelNotPermitted)
        );
    }

    #[test]
    fn mission_check_order_participant_before_lifetime() {
        let bounds = test_bounds();
        let mut mission = valid_mission();
        mission.max_participants = 0;
        mission.ttl_epochs = 0;
        assert_eq!(
            mission.validate_against(
                &bounds,
                BindingRegime::DocumentNamed,
                EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
                test_chain_id(),
                test_mission_id(),
            ),
            Err(MissionConfigError::WidensParticipantBound)
        );
    }

    // -- RFC-0985 §C4.1.3 DCS encodings and §C2.2 amendment context ----------

    fn field(id: u32, value: &[u8]) -> Vec<u8> {
        let mut out = id.to_be_bytes().to_vec();
        out.extend_from_slice(value);
        out
    }

    fn scope_bytes(kind: u16, subject: [u8; 32]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(field(1, &kind.to_be_bytes()));
        let mut subject_value = 32u32.to_be_bytes().to_vec();
        subject_value.extend_from_slice(&subject);
        out.extend(field(2, &subject_value));
        out
    }

    fn entry_bytes(scope: &[u8], policy: u16) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(field(1, scope));
        out.extend(field(2, &policy.to_be_bytes()));
        out
    }

    #[test]
    fn encode_mission_bounds_dcs_pins_field_ids_and_widths() {
        let bounds = MissionBounds {
            min_retention_policy: EpochRetentionPolicyId(0x0002),
            max_participants: 0x0102_0304,
            max_ttl_epochs: 0x0102_0304_0506_0708,
            permitted_governance_models: vec![GovernanceModelId(0x0002)],
        };
        let mut expected = Vec::new();
        expected.extend(field(1, &0x0002u16.to_be_bytes()));
        expected.extend(field(2, &0x0102_0304u32.to_be_bytes()));
        expected.extend(field(3, &0x0102_0304_0506_0708u64.to_be_bytes()));
        let mut models = 1u32.to_be_bytes().to_vec();
        models.extend_from_slice(&0x0002u16.to_be_bytes());
        expected.extend(field(4, &models));
        assert_eq!(encode_mission_bounds_dcs(&bounds), expected);
        // 4+2 + 4+4 + 4+8 + 4+(4+2) = 36 bytes.
        assert_eq!(expected.len(), 36);
    }

    #[test]
    fn encode_scope_id_dcs_pins_field_ids() {
        let scope = ScopeId::new(ScopeKind::IDENTITY, [0xAB; 32]);
        let mut expected = Vec::new();
        expected.extend(field(1, &ScopeKind::IDENTITY.0.to_be_bytes()));
        let mut subject = 32u32.to_be_bytes().to_vec();
        subject.extend_from_slice(&[0xAB; 32]);
        expected.extend(field(2, &subject));
        assert_eq!(encode_scope_id_dcs(&scope), expected);
        // 4+2 + 4+(4+32) = 46 bytes.
        assert_eq!(expected.len(), 46);
    }

    #[test]
    fn encode_chain_params_dcs_pins_fields_and_sorts_scope_entries() {
        let mut params = valid_params();
        params.retention_regime = BindingRegime::ScopeMapped;
        params.retention_policy = EpochRetentionPolicyId(0x0002);
        params.governance_model = GovernanceModelId(0x0002);
        params.blocks_per_epoch = 10;
        params.epoch_length_ms = 5_000;
        params.amendment_delay_epochs = 2;
        let scope_11 = ScopeId::new(ScopeKind::IDENTITY, [0x11; 32]);
        let scope_aa = ScopeId::new(ScopeKind::IDENTITY, [0xAA; 32]);
        params
            .retention_scope_policy
            .insert(scope_aa, EpochRetentionPolicyId(0x0002));
        params
            .retention_scope_policy
            .insert(scope_11, EpochRetentionPolicyId(0x0003));

        // Encoded ScopeId bytes are ordered lexicographically: subject 0x11
        // precedes subject 0xAA.
        let encoded_11 = scope_bytes(ScopeKind::IDENTITY.0, [0x11; 32]);
        let encoded_aa = scope_bytes(ScopeKind::IDENTITY.0, [0xAA; 32]);
        assert!(encoded_11 < encoded_aa);
        let entry_11 = entry_bytes(&encoded_11, 0x0003);
        let entry_aa = entry_bytes(&encoded_aa, 0x0002);

        let mut scope_policy = 2u32.to_be_bytes().to_vec();
        scope_policy.extend_from_slice(&entry_11);
        scope_policy.extend_from_slice(&entry_aa);

        let mut expected = Vec::new();
        expected.extend(field(1, &[BindingRegime::ScopeMapped as u8]));
        expected.extend(field(2, &0x0002u16.to_be_bytes()));
        expected.extend(field(3, &scope_policy));
        expected.extend(field(4, &0x0002u16.to_be_bytes()));
        expected.extend(field(5, &10u64.to_be_bytes()));
        expected.extend(field(6, &5_000u64.to_be_bytes()));
        expected.extend(field(7, &2u64.to_be_bytes()));
        expected.extend(field(8, &encode_mission_bounds_dcs(&params.mission_bounds)));

        let encoded = encode_chain_params_dcs(&params);
        assert_eq!(encoded, expected);

        // The entries appear in ascending encoded ScopeId order.
        let first = encoded
            .windows(entry_11.len())
            .position(|w| w == entry_11.as_slice())
            .expect("entry for scope 0x11 present");
        let second = encoded
            .windows(entry_aa.len())
            .position(|w| w == entry_aa.as_slice())
            .expect("entry for scope 0xAA present");
        assert!(first < second);
    }

    #[test]
    fn amendment_context_is_deterministic_and_binds_all_three_inputs() {
        let chain = test_chain_id();
        let proposal = [0x07u8; 32];
        let params = valid_params();

        let base = amendment_context(&chain, &proposal, &params);
        let again = amendment_context(&chain, &proposal, &params);
        assert_eq!(base.digest(), again.digest());

        let other_chain = ChainId::new("partner-mainnet").unwrap();
        assert_ne!(
            base.digest(),
            amendment_context(&other_chain, &proposal, &params).digest()
        );

        let other_proposal = [0x08u8; 32];
        assert_ne!(
            base.digest(),
            amendment_context(&chain, &other_proposal, &params).digest()
        );

        let mut other_params = params;
        other_params.blocks_per_epoch += 1;
        assert_ne!(
            base.digest(),
            amendment_context(&chain, &proposal, &other_params).digest()
        );
    }

    #[test]
    fn chain_params_amendment_allocations() {
        assert_eq!(
            CHAIN_PARAMS_AMENDMENT_DOMAIN,
            b"cipherocto/chain-params-amendment/v1"
        );
        assert_eq!(
            chain_params_amendment_purpose(),
            ProofPurpose::derive("chain-params-amendment/v1")
        );
    }
}
