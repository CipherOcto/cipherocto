//! Governance / suspension / slash authorisation types.
//!
//! Per RFC-0968 §21: every authoritative signature or registration carries
//! one of these types and is shape-validated before any chain-side effect.
//! Shape and freshness are enforced by the store layer, and signature
//! verification is performed by [`verify_governance_signature`]. The
//! preimage constructions are byte-pinned so the production signer can be
//! swapped in later without API churn.
//!
//! Three governance checks are enforced on every recorder governance path
//! (suspension, slash, retirement). Three snapshot checks are shared through
//! [`verify_governance_snapshot`]; the signature is verified separately, and
//! also shared, through [`verify_governance_signature`] and
//! [`GovernanceProof::verify_signature`]:
//!
//! - The signature is verified under the algorithm carried on the record
//!   (`governance_algorithm_id`), never an assumed default.
//! - Quorum currently requires at least `GOVERNANCE_QUORUM` **distinct**
//!   members ([`GovernanceSnapshot::meets_quorum`]); a repeated member does
//!   not count twice. Amendment 31 narrows this to exactly
//!   `GOVERNANCE_QUORUM` distinct verified active signers.
//! - The claimed set hash is the canonical hash of the shipped members
//!   ([`GovernanceSnapshot::set_hash_matches_members`]).
//!
//! **What is still open:** the member list and set hash are supplied by
//! whoever built the proof, and no `GovernanceRegistry` lookup exists in this
//! crate, so a caller can authorise itself by listing itself. RFC-0968
//! amendments 30 and 31 resolve the design: the active set is resolved from
//! chain state through `GovernanceRegistry`, and quorum is exactly
//! `GOVERNANCE_QUORUM` distinct **verified** signers. Implementation is
//! tracked in `missions/open/0968-c-governance-proof-verification.md`.

use serde::ser::SerializeSeq;
use serde::{Deserialize, Serialize};

use crate::constants::{
    BLAKE3_GOVERNANCE_SET_DOMAIN, GOVERNANCE_QUORUM, MAX_GOVERNANCE_SNAPSHOT_AGE_SECS,
};
use crate::error::ReputationError;
use crate::types::{RecorderDid, RecorderId};

/// A snapshot of the governance committee at a given moment. Every
/// authoritative proof references one of these.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GovernanceSnapshot {
    pub finalized_at_unix: u64,
    pub governance_set_hash: [u8; 32],
    pub members: Vec<[u8; 32]>,
}

impl GovernanceSnapshot {
    /// True iff this snapshot's claimed set hash is the canonical hash of the
    /// members it actually carries.
    ///
    /// [`governance_set_hash`] has been in this module the whole time, with a
    /// test for order independence, and was called from nowhere but that test.
    /// Every verification site instead compared `governance_set_hash` against
    /// the proof's own claim — two fields the caller fills in together — so a
    /// proof could claim one set hash while shipping members that hash to
    /// another and pass.
    ///
    /// **This does not make the member list trustworthy.** The members are
    /// still supplied by whoever built the proof, so an attacker authorises
    /// themselves by listing themselves. Closing that needs a registry of
    /// accepted sets, which does not exist in the tree — see
    /// `missions/open/0968-c-governance-proof-verification.md`. What this
    /// closes is the internal disagreement, which is precisely what the
    /// canonical derivation exists to make impossible.
    ///
    /// **Superseded by RFC-0968 §28 amendment 30.** The amendment replaces
    /// the caller-carried `members` list and this concatenation with
    /// `GovernanceRegistry::active_set_digest` over the length-prefixed
    /// layout; both are retired when mission 0968-c lands the registry
    /// digest.
    #[must_use]
    pub fn set_hash_matches_members(&self) -> bool {
        governance_set_hash(&self.members) == self.governance_set_hash
    }
}

#[cfg(test)]
impl GovernanceSnapshot {
    /// A snapshot whose set hash is the canonical hash of its members.
    ///
    /// Test fixtures used to pair an arbitrary literal hash with an unrelated
    /// member list, which passed while the set hash was only ever compared
    /// against the proof's own claim. `set_hash_matches_members` now rejects
    /// exactly that, so fixtures say what they mean through this constructor
    /// instead of repeating a literal nobody had to keep consistent.
    pub fn consistent(finalized_at_unix: u64, members: Vec<[u8; 32]>) -> Self {
        Self {
            finalized_at_unix,
            governance_set_hash: governance_set_hash(&members),
            members,
        }
    }
}

impl GovernanceSnapshot {
    pub fn age_secs(&self, now_unix: u64) -> u64 {
        now_unix.saturating_sub(self.finalized_at_unix)
    }

    pub fn is_fresh(&self, now_unix: u64) -> bool {
        self.age_secs(now_unix) <= MAX_GOVERNANCE_SNAPSHOT_AGE_SECS
    }

    pub fn quorum_count(&self) -> u32 {
        self.members.len() as u32
    }

    /// True iff this snapshot names at least `GOVERNANCE_QUORUM` **distinct**
    /// members.
    ///
    /// `quorum_count` alone answers the wrong question: it is `members.len()`,
    /// so repeating one 32-byte value three times satisfies it. RFC-0968 §10
    /// specifies a distinct signer set, and the anchor path's
    /// `AnchorGovernanceProof::meets_quorum` has always enforced exactly that
    /// — so the two quorum checks in this crate disagreed, and the weaker one
    /// was the one on the recorder governance paths.
    ///
    /// Distinctness is not verification: nothing here says any member signed
    /// anything. Closing the set-hash half needs a governance registry that
    /// does not exist yet, tracked in
    /// `missions/open/0968-c-governance-proof-verification.md`.
    #[must_use]
    pub fn meets_quorum(&self) -> bool {
        let mut seen: Vec<[u8; 32]> = Vec::with_capacity(self.members.len());
        for m in &self.members {
            if seen.contains(m) {
                return false;
            }
            seen.push(*m);
        }
        seen.len() as u32 >= crate::constants::GOVERNANCE_QUORUM
    }
}

/// The snapshot-level governance checks every path needs, in one place.
///
/// Freshness, the set-hash agreement, and distinct-member quorum were written
/// out five times — twice in the in-memory store, twice in the stoolap store,
/// once in retirement — and they had already drifted: the in-memory store
/// compared the two caller-supplied set-hash fields without checking either
/// against the members they shipped, and retirement checked the members but
/// not the field pair. One site caught each half of the defect; neither
/// caught both.
///
/// This mirrors [`verify_governance_signature`], which the same call sites
/// share for the same reason. A site that stops calling this cannot be
/// detected by a unit test on this function — the guard that catches it is
/// `every_governance_verification_site_calls_the_shared_snapshot_check` in
/// `octo-cli`'s security regressions.
///
/// **This still does not make the member list trustworthy.** The members are
/// supplied by whoever built the proof, so an attacker authorises themselves
/// by listing themselves. Closing that needs a registry of accepted sets,
/// tracked in `missions/open/0968-c-governance-proof-verification.md`.
///
/// `now_unix` is a parameter rather than a clock read on purpose. It used to
/// read the clock internally, and `is_fresh(0)` / `age_secs(0)` returns true /
/// zero for any `finalized_at_unix`, because `saturating_sub` from zero never
/// underflows — so a caller could pass any timestamp and freshness would hold.
/// Taking the same value the signature is verified against means freshness and
/// authenticity cannot disagree about what "now" was.
pub fn verify_governance_snapshot(
    snapshot: &GovernanceSnapshot,
    claimed_set_hash: &[u8; 32],
    now_unix: u64,
) -> Result<(), ReputationError> {
    if !snapshot.is_fresh(now_unix) {
        return Err(ReputationError::GovernanceSnapshotStale {
            age_secs: snapshot.age_secs(now_unix),
            max: crate::constants::MAX_GOVERNANCE_SNAPSHOT_AGE_SECS,
        });
    }
    if snapshot.governance_set_hash != *claimed_set_hash || !snapshot.set_hash_matches_members() {
        return Err(ReputationError::GovernanceSetHashMismatch);
    }
    if !snapshot.meets_quorum() {
        return Err(ReputationError::GovernanceQuorumNotMet {
            signatures: snapshot.quorum_count(),
            quorum: crate::constants::GOVERNANCE_QUORUM,
        });
    }
    Ok(())
}

/// Where slashed tokens are routed. RFC-0968 §21 amendment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlashDestination {
    /// Protocol treasury.
    Treasury,
    /// Tokens are destroyed.
    Burn,
    /// Rewarded to the named validator DID.
    RewardValidator { did: RecorderDid },
}

impl SlashDestination {
    pub fn discriminant(self) -> u8 {
        match self {
            Self::Treasury => 0x01,
            Self::Burn => 0x02,
            Self::RewardValidator { .. } => 0x03,
        }
    }

    pub fn matches_field(self, field: u8) -> bool {
        self.discriminant() == field
    }

    /// Canonical byte form for the chain-tx byte-equality on-wire
    /// lock (mission 0851p-a AC, RFC-0968 §21 + §23 Review-Round-7
    /// vector). The encoding is `discriminant || payload_bytes`:
    ///
    /// - `Treasury`        → `[0x01]`
    /// - `Burn`            → `[0x02]`
    /// - `RewardValidator` → `[0x03 || did.0 (52 bytes)]`
    ///
    /// Discriminant is disjoint from `AssetTag` (`0x00`/`0x01`/`0x02`)
    /// so chain-side parsers can branch first on `byte[0]`.
    pub fn canonical_bytes(self) -> Vec<u8> {
        match self {
            Self::Treasury => vec![0x01],
            Self::Burn => vec![0x02],
            Self::RewardValidator { did } => {
                let mut v = Vec::with_capacity(53);
                v.push(0x03);
                v.extend_from_slice(did.as_bytes());
                v
            }
        }
    }
}

/// Asset tag for the slashed amount. RFC-0968 §3 (mission 0851p-a gov-2 binding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetTag {
    None = 0x00,
    Octo = 0x01,
    RoleToken = 0x02,
}

impl AssetTag {
    pub fn from_discriminant(d: u8) -> Result<Self, ReputationError> {
        Ok(match d {
            0x00 => Self::None,
            0x01 => Self::Octo,
            0x02 => Self::RoleToken,
            _other => return Err(ReputationError::ChainRefInvalid("asset_tag")),
        })
    }
}

/// Authorisation for suspending or slashing a recorder. Carries a fresh
/// governance snapshot and one `signature` by `governance_pubkey`. The
/// signature is verified by [`GovernanceProof::verify_signature`]; the
/// snapshot's distinct-member quorum and set-hash consistency are verified by
/// [`verify_governance_snapshot`]. No `GovernanceRegistry` lookup exists in
/// this crate yet; see `missions/open/0968-c-governance-proof-verification.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GovernanceProof {
    /// The algorithm `signature` is verified under.
    ///
    /// Carried on the record, as on [`SuspensionAuth`], so a verifier cannot
    /// assume Ed25519 for a proof that names something else. The
    /// `governance_pubkey` doc below has always claimed this record names its
    /// algorithm; until this field existed it did not, and the claim described
    /// a field that was absent.
    pub governance_algorithm_id: octo_ident::AlgorithmId,
    /// Public key of the primary signer.
    ///
    /// A `Vec<u8>`, not `[u8; 32]`. This record names the algorithm it is
    /// verified under, so a fixed 32-byte key silently decides that algorithm
    /// before dispatch is reached — a stark-schnorr key is 33 bytes and could
    /// not be carried at all. Widened by mission 0009-cd.
    pub governance_pubkey: Vec<u8>,
    /// Recorder being suspended or slashed.
    pub recorder_id: RecorderId,
    /// BLAKE3 over the action payload — binds signature to reason.
    pub reason_hash: [u8; 32],
    /// Signature. The bytes the signature covers depend on whether
    /// `slash_destination` is `Some`:
    ///
    /// - Suspension (`slash_destination == None`):
    ///   [`governance_suspension_digest`] —
    ///   `BLAKE3(BLAKE3_REPUTATION_SUSPENSION_DOMAIN || recorder_id
    ///   || reason_hash || governance_pubkey || now_unix)`.
    /// - Slash (`slash_destination == Some(_)`):
    ///   the canonical preimage returned by
    ///   [`GovernanceProof::slash_signature_preimage`] — the
    ///   chain-tx byte-equality on-wire lock (mission 0851p-a AC,
    ///   RFC-0968 §21 + §23 Review-Round-7).
    ///
    /// Both forms are verified by [`verify_governance_signature`] — via this
    /// record's own [`GovernanceProof::verify_signature`] where a
    /// `GovernanceProof` is what was handed over.
    ///
    /// **Not through a [`SuspensionAuth`].** The suspension path verifies a
    /// different record, which carries its own `governance_algorithm_id`, so
    /// a store cannot silently fall back to Ed25519. This record carries that
    /// field too, and was verified by neither slash nor retirement until both
    /// were wired up; each has mutation-verified negative tests now. See
    /// `missions/open/0968-c-governance-proof-verification.md` for the
    /// quorum and set-hash halves, which remain open.
    pub signature: Vec<u8>,
    /// Snapshot under which this proof is valid.
    pub snapshot: GovernanceSnapshot,
    /// Hash of the governance set at snapshot time. Must match
    /// `snapshot.governance_set_hash`.
    pub governance_set_hash: [u8; 32],
    /// Slash-specific fields. `None` for suspension proofs.
    pub slash_destination: Option<SlashDestination>,
    pub slash_amount: u64,
    pub slash_asset: AssetTag,
}

impl GovernanceProof {
    /// Canonical byte preimage that the signature covers for a slash
    /// proof. Returns `None` for suspension proofs
    /// (`slash_destination == None`); returns `Some(bytes)` for slash
    /// proofs.
    ///
    /// Encoding (mission 0851p-a AC + RFC-0968 §21/§23 Review-Round-7):
    ///
    /// ```text
    /// BLAKE3(BLAKE3_REPUTATION_SUSPENSION_DOMAIN
    ///     || recorder_id.0.to_be_bytes()       // 8 bytes
    ///     || reason_hash                       // 32 bytes
    ///     || slash_destination.canonical_bytes // 1 or 53 bytes
    ///     || slash_amount.to_be_bytes()        // 8 bytes
    ///     || slash_asset as u8                 // 1 byte
    ///     || governance_pubkey                 // 32 bytes
    ///     || now_unix.to_be_bytes())           // 8 bytes
    /// ```
    ///
    /// Domain separator (`BLAKE3_REPUTATION_SUSPENSION_DOMAIN`) is
    /// the canonical domain for governance-bound actions (per
    /// `constants.rs`). The BLAKE3 outer call commits to the
    /// canonical bytes; the ed25519 signature over those 32 bytes
    /// binds all four slash fields + recorder + pubkey + timestamp.
    ///
    /// Any chain-tx layer (e.g. `octo-bootstrap`) MUST re-derive
    /// this preimage from the proof's signed fields and verify the
    /// signature against it. Doing only the field-byte-equality
    /// check (caller-supplied vs. signed) without the on-wire
    /// signature check leaves the door open to a
    /// suppress-destination-on-chain attack (RFC §3652-3653).
    pub fn slash_signature_preimage(&self, now_unix: u64) -> Option<Vec<u8>> {
        let dest = self.slash_destination.as_ref()?;
        let mut buf: Vec<u8> = Vec::with_capacity(141);
        // Domain separator (the governance-bound action domain).
        buf.extend_from_slice(crate::constants::BLAKE3_REPUTATION_SUSPENSION_DOMAIN);
        // recorder_id as 8-byte big-endian u64.
        buf.extend_from_slice(self.recorder_id.as_bytes());
        // reason_hash.
        buf.extend_from_slice(&self.reason_hash);
        // slash_destination.canonical_bytes (1 or 53 bytes).
        buf.extend_from_slice(&dest.canonical_bytes());
        // slash_amount as 8-byte big-endian u64.
        buf.extend_from_slice(&self.slash_amount.to_be_bytes());
        // slash_asset as 1 byte.
        buf.push(self.slash_asset as u8);
        // governance_pubkey.
        buf.extend_from_slice(&self.governance_pubkey);
        // now_unix as 8-byte big-endian u64.
        buf.extend_from_slice(&now_unix.to_be_bytes());
        Some(buf)
    }

    /// BLAKE3 digest of the slash signature preimage. The signature
    /// in `self.signature` is an ed25519 signature over these 32
    /// bytes. Convenience for chain-tx verification paths that need
    /// the digest without the raw preimage.
    pub fn slash_signature_digest(&self, now_unix: u64) -> Option<[u8; 32]> {
        let preimage = self.slash_signature_preimage(now_unix)?;
        let mut out = [0u8; 32];
        let digest = blake3::hash(&preimage);
        out.copy_from_slice(digest.as_bytes());
        Some(out)
    }

    /// Canonical signed digest for a *suspension* proof. See
    /// [`governance_suspension_digest`] for the byte layout.
    pub fn suspension_signature_digest(&self, now_unix: u64) -> [u8; 32] {
        governance_suspension_digest(
            &self.recorder_id,
            &self.reason_hash,
            &self.governance_pubkey,
            now_unix,
        )
    }
}

/// Canonical byte preimage that a governance **suspension** signature covers.
///
/// ```text
/// BLAKE3(BLAKE3_REPUTATION_SUSPENSION_DOMAIN
///     || recorder_id.as_bytes()      // 8 bytes, u64 BE
///     || reason_hash                // 32 bytes
///     || governance_pubkey          // 32 bytes
///     || now_unix.to_be_bytes())     // 8 bytes
/// ```
///
/// This is the Round 13 form and it is the on-wire contract: the field order
/// mirrors [`GovernanceProof::slash_signature_preimage`] (pubkey then
/// timestamp last) so the two proof kinds stay positionally consistent. It
/// binds the target recorder, the reason, the signing officer's key, and the
/// timestamp — so a proof issued for recorder A cannot authorize suspending B,
/// and a captured proof cannot be replayed at a later `now_unix`.
///
/// Note there is no `governance_set_hash` in the digest: the set hash is
/// checked against the snapshot directly, and adding it here would give two
/// conflicting preimages for the same proof.
pub fn governance_suspension_preimage(
    recorder_id: &RecorderId,
    reason_hash: &[u8; 32],
    governance_pubkey: &[u8],
    now_unix: u64,
) -> Vec<u8> {
    // Sized from the arguments rather than a literal 32 for the key: the
    // capacity is only a hint, but hardcoding Ed25519's key length here is
    // exactly the assumption the whole signature chain was widened to drop.
    let mut buf: Vec<u8> =
        Vec::with_capacity(35 + 8 + reason_hash.len() + governance_pubkey.len() + 8);
    buf.extend_from_slice(crate::constants::BLAKE3_REPUTATION_SUSPENSION_DOMAIN);
    buf.extend_from_slice(recorder_id.as_bytes());
    buf.extend_from_slice(reason_hash);
    buf.extend_from_slice(governance_pubkey);
    buf.extend_from_slice(&now_unix.to_be_bytes());
    buf
}

/// BLAKE3 of [`governance_suspension_preimage`] — the 32 bytes the ed25519
/// signature covers.
pub fn governance_suspension_digest(
    recorder_id: &RecorderId,
    reason_hash: &[u8; 32],
    governance_pubkey: &[u8],
    now_unix: u64,
) -> [u8; 32] {
    let preimage =
        governance_suspension_preimage(recorder_id, reason_hash, governance_pubkey, now_unix);
    let mut out = [0u8; 32];
    out.copy_from_slice(blake3::hash(&preimage).as_bytes());
    out
}

/// Verify a governance suspension/slash signature. **The single choke point**
/// for this check — every `ReputationStore::verify_governance_suspension`
/// implementation delegates here rather than re-deriving the preimage, so the
/// three store impls cannot drift apart.
///
/// Dispatches through `AlgorithmRegistry` on `algorithm_id` rather than
/// building an Ed25519 `VerifyingKey` here (RFC-0009 AC#11). The
/// algorithm is a parameter because a governance key arrives as 32 raw
/// bytes with nothing to name an algorithm; the caller knows which
/// algorithm that key speaks.
///
/// Returns `Ok(())` only when the signature over
/// [`governance_suspension_digest`] verifies against `governance_pubkey`
/// under `algorithm_id`. A zero pubkey, a signature of the wrong length, a
/// malformed key, an unregistered algorithm, and a genuine signature
/// mismatch all return `GovernanceSignatureInvalid` — the error does not
/// distinguish them, so a caller cannot use the error to learn which key
/// was tried or whether the deployment supports the algorithm at all.
#[allow(clippy::too_many_arguments)]
pub fn verify_governance_signature(
    algorithm_id: &octo_ident::AlgorithmId,
    governance_pubkey: &[u8],
    recorder_id: &RecorderId,
    reason_hash: &[u8; 32],
    signature: &[u8],
    now_unix: u64,
) -> Result<(), ReputationError> {
    // The zero-key sentinel, checked without assuming a length. Comparing
    // against a literal 32-byte array would silently never fire for any
    // algorithm whose keys are a different size — a check that looks
    // present and is unreachable.
    if governance_pubkey.iter().all(|b| *b == 0) {
        return Err(ReputationError::GovernanceSignatureInvalid);
    }
    // NO length pre-filter here. An earlier version coerced the signature
    // to `[u8; 64]` before dispatch, which would have refused every
    // algorithm whose signatures are not 64 bytes — reported as
    // `GovernanceSignatureInvalid`, indistinguishable from a genuinely
    // bad signature. That is the same silent-wrong-answer shape AC#11
    // exists to prevent, just moved up a layer: a hardcoded Ed25519
    // property surviving the dispatch refactor. The registered algorithm
    // reports `BadSignatureLength` itself, and a short slice reaches it
    // safely because the implementation checks length before converting.
    let message =
        governance_suspension_digest(recorder_id, reason_hash, governance_pubkey, now_unix);
    dispatch_governance_check(algorithm_id, governance_pubkey, &message, signature)
}

/// The single `AlgorithmRegistry` dispatch site for governance signatures.
///
/// Both `verify_governance_signature` and `GovernanceProof::verify_signature`
/// route through here. A second `verify_dispatch` call would be a second
/// place for the algorithm choice to drift, which is what guard C-4 asserts
/// against.
fn dispatch_governance_check(
    algorithm_id: &octo_ident::AlgorithmId,
    governance_pubkey: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), ReputationError> {
    octo_algo_ed25519::verify_dispatch(algorithm_id, governance_pubkey, message, signature)
        .map_err(|_| ReputationError::GovernanceSignatureInvalid)
}

impl GovernanceProof {
    /// Verify this proof's signature against the preimage its own shape selects.
    ///
    /// A proof carrying `slash_destination` is signed over
    /// [`GovernanceProof::slash_signature_preimage`], which binds the
    /// destination, amount and
    /// asset too. A proof without one is a suspension and is signed over
    /// [`governance_suspension_digest`]. Choosing by the record's own shape is
    /// what stops a caller signing the cheap preimage and presenting a slash
    /// against the expensive one.
    ///
    /// `slash_signature_digest` returns `None` only when
    /// `slash_destination` is `None`, which is exactly the suspension case, so
    /// the fallback arm cannot fail to produce a digest.
    pub fn verify_signature(&self, now_unix: u64) -> Result<(), ReputationError> {
        let message = match self.slash_signature_digest(now_unix) {
            Some(digest) => digest.to_vec(),
            None => self.suspension_signature_digest(now_unix).to_vec(),
        };
        // The zero-key sentinel, matching `verify_governance_signature`. A
        // check written against a fixed-size literal would never fire for an
        // algorithm whose keys are a different size.
        if self.governance_pubkey.iter().all(|b| *b == 0) {
            return Err(ReputationError::GovernanceSignatureInvalid);
        }
        // No length pre-filter, for the reason the free function gives: the
        // registered algorithm reports `BadSignatureLength` itself.
        dispatch_governance_check(
            &self.governance_algorithm_id,
            &self.governance_pubkey,
            &message,
            &self.signature,
        )
    }
}

/// The algorithm a freshly built [`SuspensionAuth`] is stamped with.
///
/// Used by constructors and tests only. Once an auth record exists, the
/// algorithm travels **on the record** — see [`SuspensionAuth`]. This
/// function is the mint-time default, not a verifier assumption.
#[must_use]
pub fn default_governance_algorithm_id() -> octo_ident::AlgorithmId {
    octo_algo_ed25519::ed25519_algorithm_id()
}

/// Authorisation for `verify_governance_suspension` (read-side). Carries
/// `(auth: &&SuspensionAuth, snapshot: &&GovernanceSnapshot, now_unix)` per
/// the canonical `ReputationStore` trait signature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuspensionAuth {
    /// The algorithm `signature` is verified under.
    ///
    /// The algorithm travels with the authorization rather than being
    /// assumed by the verifier. A verifier that supplies its own
    /// algorithm instead is checking the signature under a key that may
    /// not be the one that signed it — the silent wrong answer RFC-0009
    /// AC#11 exists to prevent.
    pub governance_algorithm_id: octo_ident::AlgorithmId,
    /// Carries whatever key length the named algorithm uses.
    ///
    /// Widened by mission 0009-cd. Holding this at 32 bytes while carrying
    /// `governance_algorithm_id` made the id decorative for any algorithm with
    /// other-sized keys: the record could name one and never carry it.
    pub governance_pubkey: Vec<u8>,
    pub recorder_id: RecorderId,
    pub reason_hash: [u8; 32],
    pub signature: Vec<u8>,
    pub snapshot: GovernanceSnapshot,
    pub governance_set_hash: [u8; 32],
}

/// 8-field ChainRef verification contract per RFC-0968 §21 Review Round 8.
/// Every recorder registration carries one. Each field must validate before
/// the 3-guard stake check is evaluated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainRef {
    pub chain_id: u32,
    pub block_height: u64,
    pub tx_hash: [u8; 32],
    pub recorder_did: RecorderDid,
    pub octo_stake: u64,
    pub role_stake: u64,
    pub role_token_kind: u32,
    pub lock_until_unix: u64,
}

impl ChainRef {
    /// 8-field validation. Each field has a structural rule; failure returns
    /// `ChainRefInvalid("field_name")`.
    pub fn verify(&self) -> Result<(), ReputationError> {
        if self.chain_id == 0 {
            return Err(ReputationError::ChainRefInvalid("chain_id"));
        }
        if self.block_height == 0 {
            return Err(ReputationError::ChainRefInvalid("block_height"));
        }
        if self.tx_hash == [0u8; 32] {
            return Err(ReputationError::ChainRefInvalid("tx_hash"));
        }
        if self.octo_stake == 0 {
            return Err(ReputationError::ChainRefInvalid("octo_stake"));
        }
        if self.role_stake == 0 {
            return Err(ReputationError::ChainRefInvalid("role_stake"));
        }
        if self.role_token_kind == 0 {
            return Err(ReputationError::ChainRefInvalid("role_token_kind"));
        }
        if self.lock_until_unix == 0 {
            return Err(ReputationError::ChainRefInvalid("lock_until_unix"));
        }
        Ok(())
    }
}

/// Compute the governance set hash under the governance-set domain.
/// `BLAKE3(BLAKE3_GOVERNANCE_SET_DOMAIN || sorted_member_pubkeys_concat)`.
///
/// Interim helper: RFC-0968 §28 amendment 30 pins the active-set digest as
/// `BLAKE3(BLAKE3_GOVERNANCE_SET_DOMAIN || L || p_1 || ... || L || p_n)` with
/// `u32` big-endian length prefixes and registry authority; this concatenation
/// is superseded by that layout and is retired when mission 0968-c lands.
pub fn governance_set_hash(members: &[[u8; 32]]) -> [u8; 32] {
    let mut sorted: Vec<[u8; 32]> = members.to_vec();
    sorted.sort_unstable();
    let mut hasher = blake3::Hasher::new();
    hasher.update(BLAKE3_GOVERNANCE_SET_DOMAIN);
    for m in &sorted {
        hasher.update(m);
    }
    let out = hasher.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(out.as_bytes());
    arr
}

/// Required quorum size per RFC-0968 §28 amendments 26 and 31.
pub fn required_quorum() -> u32 {
    GOVERNANCE_QUORUM
}

// ---------------------------------------------------------------------------
// Phase 1 AC canonical types — added per mission 0968-p1-symbol-alignment
// (Path A). Each is a thin envelope that mirrors the canonical pre-RFC-
// 0968-A1 type names cited in the mission's AC body. The substrate
// already carries the substrate-specific names (`ChainRef`, `AttestorAuth`,
// etc.); these aliases let AC text reference canonical names without
// forcing AC-body rewrites (Path B). Both paths exist; AC body text is
// the authoritative surface, and these types give the cited canonical
// names a substrate presence.
// ---------------------------------------------------------------------------

/// Authorisation for resuming a recorder post-suspension. Carries the
/// `resume_at_unix` timestamp + the governance snapshot under which the
/// resume is authorised. Shape mirrors `GovernanceProof` (no slash
/// fields). Drift bound by `MAX_RESUME_DRIFT_SECS`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumeProof {
    /// Widened by mission 0009-cd to match the other governance records, for
    /// the same reason: a 32-byte slot decides the algorithm in advance.
    pub governance_pubkey: Vec<u8>,
    pub recorder_id: RecorderId,
    pub resume_at_unix: u64,
    pub signature: Vec<u8>,
    pub snapshot: GovernanceSnapshot,
    pub governance_set_hash: [u8; 32],
}

/// Reader-side authorisation envelope. Carries the requesting reader
/// identity + freshness window. Distinct from `AttestorAuth` (which
/// carries attestor-side transport metadata). The role bit is enforced
/// at the read-side `ReputationStore::query_*` boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReaderAuth {
    pub reader_id: RecorderId,
    pub requested_at_unix: u64,
}

/// Retention-side authorisation envelope. Internal-only: carries an
/// attestor auth + the retention role bit (`RETENTION_ROLE`). The
/// `auth` field is `AttestorAuth` per the substrate convention;
/// the retention domain separator is applied at the retention boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetentionAuth {
    pub auth: AttestorAuth,
}

// ---------------------------------------------------------------------------
// Attestor types — RFC-0968 §12 + amendments 22, 28
//
// An Attestor is a replication peer that signs `Attestation` records
// indicating it has observed a `SignalEvent` gossiped from another node.
// Attestors are NOT authoritative — the recorder's signature is the only
// authority for the event itself. Attestor signatures are transport
// metadata that boost a `reputation_event` from "seen by 1 node" to "seen
// by N nodes" for quorum purposes.
// ---------------------------------------------------------------------------

use crate::types::EventId;

/// 52-byte attestor DID, structurally identical to `RecorderDid` but kept
/// as a distinct newtype so the type system prevents a recorder from
/// passing as an attestor (or vice versa) without explicit conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttestorId(#[serde(with = "hex::serde")] [u8; 52]);

impl AttestorId {
    pub const fn from_array(arr: [u8; 52]) -> Self {
        Self(arr)
    }

    pub fn as_bytes(&self) -> &[u8; 52] {
        &self.0
    }
}

/// Lightweight attestor registration record per RFC-0968 §12 amendment
/// 22. Stored in the `reputation_attestors` table. `peer_set_id` is the
/// libp2p peer-set identifier; the same attestor may register multiple
/// peer-set IDs over its lifetime (e.g., after key rotation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttestorRegistration {
    /// Canonical attestor DID.
    pub attestor_did: AttestorId,
    /// ed25519 public key of the attestor.
    pub pubkey: [u8; 32],
    /// libp2p peer-set identifier (32 bytes, opaque).
    pub peer_set_id: [u8; 32],
    /// Unix seconds at registration request.
    pub requested_at_unix: u64,
    /// Unix seconds at registration finalization.
    pub registered_at_unix: u64,
}

/// Attestor authentication envelope carried in gossip frames. Real
/// signature verification is deferred to the signer subsystem; the
/// shape + freshness checks land now so the production signer can be
/// swapped in later without API churn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttestorAuth {
    /// ed25519 public key of the attestor.
    pub attestor_pubkey: [u8; 32],
    /// Attestor DID — must satisfy `attestor_did == derived from attestor_pubkey`.
    pub attestor_did: AttestorId,
    /// `BLAKE3(BLAKE3_REPUTATION_AUDIT_NONCE_DOMAIN || attestor_did || event_id || observed_at_unix)`.
    pub event_digest: [u8; 32],
    /// ed25519 signature over `BLAKE3(BLAKE3_REPUTATION_AUDIT_NONCE_DOMAIN || attestor_did || event_id || observed_at_unix)`.
    pub signature: Vec<u8>,
    /// Unix seconds when the attestor observed the event.
    pub observed_at_unix: u64,
    /// Source mission this attestation came from (cross-mission bridge).
    pub source_mission: String,
    /// Source domain within the source mission.
    pub source_domain: String,
}

/// A single attestation record — one row in `reputation_attestations`.
/// Records that a specific `AttestorId` observed `event_id` at a specific
/// `observed_at_unix`. Multiple attestors per event are stored as
/// multiple rows; the `attestor_quorum_reached` count distinct rows.
///
/// `recorder_did`, `source_mission`, `source_domain` are envelope-level
/// fields (mission 0968 Phase 4, RFC-0968 §12): the recorder is the
/// publisher of the inner event, and the source mission/domain trace
/// provenance across the mesh. They are required by the v004 schema
/// (`reputation_attestations`) and are persisted on every attestation
/// row so quorum and catch-up can be filtered without a join.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attestation {
    /// Storage-assigned monotonic attestation id.
    pub attestation_id: u64,
    /// Attestor that observed the event.
    pub attestor: AttestorId,
    /// Recorder whose event is being attested. Identifies the row in
    /// `reputation_events` whose DID the attestation is for.
    pub recorder_did: RecorderDid,
    /// Event being attested.
    pub event_id: EventId,
    /// ed25519 signature from the attestor.
    pub signature: Vec<u8>,
    /// Unix seconds when the attestor observed the event.
    pub observed_at_unix: u64,
    /// Unix seconds when the attestation was received by the local store.
    pub received_at_unix: u64,
    /// Source mission identifier (matches the enclosing envelope's
    /// `source_mission`; e.g., `mon:whatsapp:phase-1`).
    pub source_mission: String,
    /// Source domain within the source mission (matches the enclosing
    /// envelope's `source_domain`).
    pub source_domain: String,
}

// =========================================================================
// Anchor-specific governance types (mission 0968a2, RFC-0955-R1
// §"ReputationAnchorBatch" lines 177-200).
//
// Path (a) reconciliation: the existing `GovernanceSnapshot` (lines 21-25)
// and `GovernanceProof` (line 113+) are semantically distinct
// slash/suspension authorization envelopes tied to RFC-0968 §3
// retirement + SuspensionAuth flows. In-place evolution would remove data
// required by current RFC-0968 authorization flows. Path (b) was
// reviewed in mission 0968a2 Round 7 and found unsafe. Path (a) —
// defined here under new names — preserves existing auth.rs callers
// while keeping the anchoring wire schema distinct.
// =========================================================================

/// Anchor-side governance snapshot (RFC-0955-R1 §"ReputationAnchorBatch"
/// `Snapshot` lines 177-200). Carries the block + epoch + timestamp
/// fingerprint under which the anchor batch is bound. Distinct from
/// the existing `GovernanceSnapshot` (line 21) which carries
/// membership data for retirement/suspension authorization flows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorGovernanceSnapshot {
    /// Block height at which the snapshot was finalized on-chain.
    pub block_height: u64,
    /// Governance epoch identifier (typically `governance_set_hash`
    /// truncated or a numeric roll-up).
    pub epoch: u64,
    /// Unix timestamp at which the snapshot was finalized.
    pub finalized_at_unix: u64,
}

impl AnchorGovernanceSnapshot {
    /// Encode for digest inclusion: 8-byte big-endian block + 8-byte
    /// epoch + 8-byte timestamp = 24 bytes. Raw bytes — domain
    /// separation is the caller's responsibility (the batch digest
    /// applies `BLAKE3_REPUTATION_ANCHOR_DOMAIN` upstream before
    /// folding the result of this function).
    pub fn canonical_bytes(&self) -> [u8; 24] {
        let mut out = [0u8; 24];
        out[..8].copy_from_slice(&self.block_height.to_be_bytes());
        out[8..16].copy_from_slice(&self.epoch.to_be_bytes());
        out[16..24].copy_from_slice(&self.finalized_at_unix.to_be_bytes());
        out
    }
}

/// 64-byte ed25519 signature with raw-byte serde form (bypasses
/// `hex::serde` to keep postcard storage compact).
///
/// `[u8; 64]` does not impl `Serialize`/`Deserialize` by default
/// (serde only ships impls for arrays up to `[T; 32]`). The previous
/// design used `#[serde(with = "hex::serde")]` — that adapter emits
/// a length-prefixed hex string for *every* serializer, including
/// postcard, so the v012 BLOB column would have contained a hex
/// string instead of 64 raw bytes. The newtype below serializes as
/// a fixed-length 64-byte sequence via `serialize_seq` — raw bytes
/// on postcard / bincode, 64-element array on JSON.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AnchorSignature(pub [u8; 64]);

impl AnchorSignature {
    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl core::fmt::Debug for AnchorSignature {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Hex form for human readability (matches the existing
        // RecorderDid / EventId Debug pattern).
        write!(f, "AnchorSignature(0x")?;
        for b in &self.0 {
            write!(f, "{:02x}", b)?;
        }
        write!(f, ")")
    }
}

impl Serialize for AnchorSignature {
    fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut seq = s.serialize_seq(Some(64))?;
        for b in &self.0 {
            seq.serialize_element(b)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for AnchorSignature {
    fn deserialize<D>(d: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct SeqVisitor;

        impl<'de> serde::de::Visitor<'de> for SeqVisitor {
            type Value = AnchorSignature;

            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "a 64-byte sequence")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut arr = [0u8; 64];
                for (i, slot) in arr.iter_mut().enumerate() {
                    *slot = seq
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(i, &self))?;
                }
                Ok(AnchorSignature(arr))
            }
        }

        d.deserialize_seq(SeqVisitor)
    }
}

/// Anchor-side governance signer (RFC-0955-R1 §"ReputationAnchorBatch"
/// `Signer` lines 177-200). 32-byte ed25519 pubkey + 64-byte signature
/// over the snapshot binding. Both fields are raw bytes on every
/// serializer — `pubkey: [u8; 32]` is natively supported by serde;
/// `signature: AnchorSignature` (newtype) bypasses the `[T; 64]` gap.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorGovernanceSigner {
    pub pubkey: [u8; 32],
    pub signature: AnchorSignature,
}

impl core::fmt::Debug for AnchorGovernanceSigner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // pubkey as hex (compact), signature via its Debug impl.
        write!(f, "AnchorGovernanceSigner {{ pubkey: 0x")?;
        for b in &self.pubkey {
            write!(f, "{:02x}", b)?;
        }
        write!(f, ", signature: {:?} }}", self.signature)
    }
}

impl AnchorGovernanceSigner {
    /// Canonical bytes: 32-byte pubkey || 64-byte signature = 96 bytes.
    pub fn canonical_bytes(&self) -> [u8; 96] {
        let mut out = [0u8; 96];
        out[..32].copy_from_slice(&self.pubkey);
        out[32..96].copy_from_slice(&self.signature.0);
        out
    }
}

/// Anchor-side governance proof (RFC-0955-R1 §"ReputationAnchorBatch"
/// `Proof` lines 177-200). Carries the multi-sig set attesting the
/// anchor's binding to the governance snapshot. A valid proof has
/// exactly `GOVERNANCE_QUORUM` (= 3) distinct signers per RFC-0968 §10.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorGovernanceProof {
    pub signers: Vec<AnchorGovernanceSigner>,
}

impl core::fmt::Debug for AnchorGovernanceProof {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AnchorGovernanceProof")
            .field("signers.len()", &self.signers.len())
            .finish()
    }
}

impl AnchorGovernanceProof {
    /// True iff the proof carries exactly the canonical quorum count
    /// (3 distinct signers per RFC-0968 §10 + RFC-0955-R1 §"Governance
    /// Snapshot Binding"). Distinctness is checked on `pubkey`; two
    /// signers with the same pubkey count once.
    pub fn meets_quorum(&self) -> bool {
        if self.signers.len() as u32 != crate::constants::GOVERNANCE_QUORUM {
            return false;
        }
        // Seen-set sized exactly to `GOVERNANCE_QUORUM` — the length
        // check above guarantees `n` ranges 0..GOVERNANCE_QUORUM.
        let mut seen: [[u8; 32]; crate::constants::GOVERNANCE_QUORUM as usize] =
            [[0u8; 32]; crate::constants::GOVERNANCE_QUORUM as usize];
        for (n, s) in self.signers.iter().enumerate() {
            if seen[..n].iter().any(|p| p == &s.pubkey) {
                return false;
            }
            seen[n] = s.pubkey;
        }
        true
    }

    /// Encode the proof body for digest inclusion: per-signer
    /// `canonical_bytes()` concatenated in declaration order. Length
    /// is fixed at `GOVERNANCE_QUORUM * 96` bytes (= 288) when the
    /// proof is well-formed.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.signers.len() * 96);
        for s in &self.signers {
            out.extend_from_slice(&s.canonical_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::MAX_GOVERNANCE_SNAPSHOT_AGE_SECS;
    use ed25519_dalek::{Signer as _, SigningKey};

    fn dummy_snapshot(now: u64) -> GovernanceSnapshot {
        GovernanceSnapshot::consistent(now, vec![[1u8; 32], [2u8; 32], [3u8; 32]])
    }

    #[test]
    fn snapshot_age_zero_is_fresh() {
        let s = dummy_snapshot(1000);
        assert_eq!(s.age_secs(1000), 0);
        assert!(s.is_fresh(1000));
    }

    #[test]
    fn snapshot_stale_after_max_age() {
        let s = dummy_snapshot(1000);
        let stale = 1000 + MAX_GOVERNANCE_SNAPSHOT_AGE_SECS + 1;
        assert!(!s.is_fresh(stale));
    }

    #[test]
    fn quorum_is_three() {
        assert_eq!(required_quorum(), 3);
    }

    #[test]
    fn chain_ref_rejects_zero_chain_id() {
        let cr = ChainRef {
            chain_id: 0,
            block_height: 1,
            tx_hash: [1u8; 32],
            recorder_did: RecorderDid::from_array([0u8; 52]),
            octo_stake: 4000,
            role_stake: 1000,
            role_token_kind: 1,
            lock_until_unix: 9999999999,
        };
        let err = cr.verify().unwrap_err();
        assert_eq!(err.discriminant(), 0x29);
    }

    #[test]
    fn chain_ref_accepts_well_formed() {
        let cr = ChainRef {
            chain_id: 7,
            block_height: 100,
            tx_hash: [1u8; 32],
            recorder_did: RecorderDid::from_array([0u8; 52]),
            octo_stake: 4000,
            role_stake: 1000,
            role_token_kind: 1,
            lock_until_unix: 9_999_999_999,
        };
        assert!(cr.verify().is_ok());
    }

    #[test]
    fn governance_set_hash_is_order_independent() {
        let a = [[1u8; 32], [2u8; 32], [3u8; 32]];
        let b = [[3u8; 32], [1u8; 32], [2u8; 32]];
        assert_eq!(governance_set_hash(&a), governance_set_hash(&b));
    }

    // -- Chain-tx byte-equality on-wire lock (mission 0851p-a AC) --

    fn dummy_proof() -> GovernanceProof {
        let now: u64 = 1_700_000_000;
        GovernanceProof {
            governance_algorithm_id: crate::auth::default_governance_algorithm_id(),
            governance_pubkey: vec![7u8; 32],
            recorder_id: RecorderId::from_u64(42),
            reason_hash: [0xAB; 32],
            signature: vec![0u8; 96],
            governance_set_hash: dummy_snapshot(now).governance_set_hash,
            snapshot: dummy_snapshot(now),
            slash_destination: Some(SlashDestination::Treasury),
            slash_amount: 1_000,
            slash_asset: AssetTag::Octo,
        }
    }

    #[test]
    fn slash_signature_preimage_is_none_for_suspension() {
        // Suspension proofs have no slash fields; preimage MUST
        // be `None` so the suspension signature path stays separate.
        let mut p = dummy_proof();
        p.slash_destination = None;
        assert!(p.slash_signature_preimage(1_700_000_000).is_none());
        assert!(p.slash_signature_digest(1_700_000_000).is_none());
    }

    #[test]
    fn slash_signature_preimage_includes_all_signed_fields() {
        // Deterministic byte-level shape pin. The preimage layout is
        // the on-wire lock contract — chain-tx layer MUST verify the
        // signature against BLAKE3 of these exact bytes.
        let p = dummy_proof();
        let pre = p.slash_signature_preimage(1_700_000_000).unwrap();
        let domain = crate::constants::BLAKE3_REPUTATION_SUSPENSION_DOMAIN;
        // Domain (35) + recorder_id (8) + reason_hash (32) +
        // dest canonical (1 for Treasury) + amount (8) + asset (1) +
        // pubkey (32) + now (8) = 125 bytes.
        assert_eq!(
            pre.len(),
            domain.len() + 8 + 32 + 1 + 8 + 1 + 32 + 8,
            "preimage length mismatch — on-wire contract changed"
        );
        // Domain separator is at the head.
        assert_eq!(&pre[..domain.len()], domain);
        // recorder_id (u64 BE) immediately after the domain.
        let off = domain.len();
        assert_eq!(&pre[off..off + 8], &42u64.to_be_bytes());
        // reason_hash at offset off+8 .. off+40.
        assert_eq!(&pre[off + 8..off + 40], &[0xAB; 32]);
        // slash_destination (1 byte) at offset off+40: 0x01 = Treasury.
        assert_eq!(pre[off + 40], 0x01);
        // slash_amount (u64 BE) at offset off+41 .. off+49.
        assert_eq!(&pre[off + 41..off + 49], &1_000u64.to_be_bytes());
        // slash_asset (1 byte) at offset off+49: 0x01 = Octo.
        assert_eq!(pre[off + 49], 0x01);
        // governance_pubkey at offset off+50 .. off+82.
        assert_eq!(&pre[off + 50..off + 82], &[7u8; 32]);
        // now_unix (u64 BE) at offset off+82 .. off+90.
        assert_eq!(&pre[off + 82..off + 90], &1_700_000_000u64.to_be_bytes());
    }

    #[test]
    fn slash_signature_preimage_changes_with_each_signed_field() {
        // Every signed field is bound: mutating ANY of them changes
        // the preimage (and therefore the BLAKE3 digest the
        // signature covers). This is the on-wire byte-equality lock.
        let now = 1_700_000_000;
        let base = dummy_proof();
        let base_digest = base.slash_signature_digest(now).unwrap();
        // Mutate destination.
        let mut p = base.clone();
        p.slash_destination = Some(SlashDestination::Burn);
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate amount.
        let mut p = base.clone();
        p.slash_amount = 9_999;
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate asset.
        let mut p = base.clone();
        p.slash_asset = AssetTag::RoleToken;
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate recorder_id.
        let mut p = base.clone();
        p.recorder_id = RecorderId::from_u64(43);
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate governance_pubkey.
        let mut p = base.clone();
        p.governance_pubkey = vec![8u8; 32];
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate reason_hash.
        let mut p = base.clone();
        p.reason_hash = [0xCD; 32];
        assert_ne!(p.slash_signature_digest(now).unwrap(), base_digest);
        // Mutate now_unix.
        assert_ne!(
            base.slash_signature_digest(now + 1).unwrap(),
            base_digest,
            "now_unix is part of the preimage — replay protection"
        );
    }

    #[test]
    fn slash_signature_preimage_differs_per_destination_variant() {
        // RewardValidator MUST include the 52-byte DID in the preimage;
        // Treasury and Burn are 1-byte discriminants. The on-wire
        // encoding therefore differs by 52 bytes.
        let now = 1_700_000_000;
        let mut base = dummy_proof();
        let pre_treasury = base.slash_signature_preimage(now).unwrap();
        base.slash_destination = Some(SlashDestination::Burn);
        let pre_burn = base.slash_signature_preimage(now).unwrap();
        let reward_did = RecorderDid::from_array([0xEE; 52]);
        base.slash_destination = Some(SlashDestination::RewardValidator { did: reward_did });
        let pre_reward = base.slash_signature_preimage(now).unwrap();
        assert_eq!(pre_treasury.len(), pre_burn.len());
        assert_eq!(pre_reward.len(), pre_treasury.len() + 52);
        let domain = crate::constants::BLAKE3_REPUTATION_SUSPENSION_DOMAIN;
        let dest_off = domain.len() + 8 + 32;
        // The destination encoding sits at the same offset for all 3
        // variants, so chain-tx parsers can read it deterministically.
        assert_eq!(pre_treasury[dest_off], 0x01);
        assert_eq!(pre_burn[dest_off], 0x02);
        assert_eq!(pre_reward[dest_off], 0x03);
        // RewardValidator DID bytes follow the discriminant.
        assert_eq!(
            &pre_reward[dest_off + 1..dest_off + 1 + 52],
            reward_did.as_bytes()
        );
    }

    #[test]
    fn slash_destination_canonical_bytes_encoding() {
        assert_eq!(SlashDestination::Treasury.canonical_bytes(), vec![0x01]);
        assert_eq!(SlashDestination::Burn.canonical_bytes(), vec![0x02]);
        let did = RecorderDid::from_array([0xCD; 52]);
        let mut expected = vec![0x03];
        expected.extend_from_slice(did.as_bytes());
        assert_eq!(
            SlashDestination::RewardValidator { did }.canonical_bytes(),
            expected
        );
    }

    // ----- AnchorGovernanceProof (mission 0968a2 AC #12) -----

    fn pk(seed: u8) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[0] = seed;
        out
    }

    fn sig(seed: u8) -> AnchorSignature {
        let mut out = [0u8; 64];
        out[0] = seed;
        AnchorSignature(out)
    }

    fn signer_with_pubkey(seed: u8) -> AnchorGovernanceSigner {
        AnchorGovernanceSigner {
            pubkey: pk(seed),
            signature: sig(seed),
        }
    }

    /// Empty `signers` vec (the `anchor_job.rs::plan_batches` placeholder)
    /// MUST fail `meets_quorum()`.
    ///
    /// The placeholder `plan_batches` actually writes is exactly this, so
    /// this test documents the shape the deferred pre-flight gate will have
    /// to catch. **It does not document behaviour the runtime has today.**
    /// `meets_quorum()` has no production caller: the hook into
    /// `anchor_job.rs` is deferred and tracked in mission 0968a2. The test
    /// pins a property of the helper so that when the gate is wired it starts
    /// from a correct baseline — not a claim that batches are being refused.
    #[test]
    fn anchor_governance_proof_placeholder_empty_fails_quorum() {
        let proof = AnchorGovernanceProof { signers: vec![] };
        assert!(
            !proof.meets_quorum(),
            "empty signers MUST NOT meet quorum (plan_batches placeholder)"
        );
    }

    /// 3 distinct signers pass.
    #[test]
    fn anchor_governance_proof_three_distinct_signers_passes() {
        let proof = AnchorGovernanceProof {
            signers: vec![
                signer_with_pubkey(0x01),
                signer_with_pubkey(0x02),
                signer_with_pubkey(0x03),
            ],
        };
        assert!(proof.meets_quorum(), "3 distinct signers MUST meet quorum");
    }

    /// 3 signers with one duplicate pubkey fails (distinctness rule).
    #[test]
    fn anchor_governance_proof_duplicate_pubkey_rejects() {
        let proof = AnchorGovernanceProof {
            signers: vec![
                signer_with_pubkey(0x01),
                signer_with_pubkey(0x01),
                signer_with_pubkey(0x02),
            ],
        };
        assert!(
            !proof.meets_quorum(),
            "duplicate pubkey MUST NOT meet quorum (3-of-3 distinct-set)"
        );
    }

    /// 2 signers fail (length mismatch against `GOVERNANCE_QUORUM = 3`).
    #[test]
    fn anchor_governance_proof_two_signers_rejects() {
        let proof = AnchorGovernanceProof {
            signers: vec![signer_with_pubkey(0x01), signer_with_pubkey(0x02)],
        };
        assert!(
            !proof.meets_quorum(),
            "2 signers MUST NOT meet quorum (length != GOVERNANCE_QUORUM = 3)"
        );
    }

    /// 4 signers fail (overshoot).
    #[test]
    fn anchor_governance_proof_four_signers_rejects() {
        let proof = AnchorGovernanceProof {
            signers: vec![
                signer_with_pubkey(0x01),
                signer_with_pubkey(0x02),
                signer_with_pubkey(0x03),
                signer_with_pubkey(0x04),
            ],
        };
        assert!(
            !proof.meets_quorum(),
            "4 signers MUST NOT meet quorum (length != GOVERNANCE_QUORUM = 3)"
        );
    }

    /// `AnchorSignature` byte length is 64 and Debug form starts with
    /// the `0x` prefix (regression guard for the `hex::serde` removal).
    /// The strong end-to-end regression guard lives in
    /// `scripts/verify_canonical_blobs.py` — an independent Python
    /// implementation using `hashlib.blake3` reproduces the 3 pinned
    /// `CANONICAL_ANCHOR_BLOB_*` vectors byte-identically per
    /// RFC-0955-R1 line 422. If `hex::serde` were reintroduced, the
    /// digest input bytes would change and the Python validator
    /// would diverge from the Rust output.
    #[test]
    fn anchor_signature_byte_length_and_debug_format() {
        let s = AnchorSignature([0xAB; 64]);
        assert_eq!(s.0.len(), 64);
        let dbg = format!("{:?}", s);
        assert!(
            dbg.starts_with("AnchorSignature(0x"),
            "Debug form must be hex-prefixed (got: {dbg})"
        );
        assert!(dbg.ends_with(")"), "Debug form must close with ')'");
    }

    // -- C-4: governance suspension signatures are actually verified --

    /// Build a correctly signed suspension proof: the officer signs the
    /// canonical digest with their real key.
    fn signed_suspension_proof(now: u64) -> (SigningKey, GovernanceProof) {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk = sk.verifying_key().to_bytes();
        let recorder_id = RecorderId::from_u64(42);
        let reason_hash = [0xAB; 32];
        let digest = governance_suspension_digest(&recorder_id, &reason_hash, &pk, now);
        let signature = sk.sign(&digest).to_bytes().to_vec();
        let proof = GovernanceProof {
            governance_algorithm_id: crate::auth::default_governance_algorithm_id(),
            governance_pubkey: pk.to_vec(),
            recorder_id,
            reason_hash,
            signature,
            governance_set_hash: dummy_snapshot(now).governance_set_hash,
            snapshot: dummy_snapshot(now),
            slash_destination: None,
            slash_amount: 0,
            slash_asset: AssetTag::None,
        };
        (sk, proof)
    }

    #[test]
    fn a_correctly_signed_suspension_proof_verifies() {
        let now = 1_700_000_000u64;
        let (_sk, p) = signed_suspension_proof(now);
        assert_eq!(
            p.suspension_signature_digest(now),
            p.suspension_signature_digest(now)
        );
        verify_governance_signature(
            &default_governance_algorithm_id(),
            &p.governance_pubkey,
            &p.recorder_id,
            &p.reason_hash,
            &p.signature,
            now,
        )
        .expect("a genuine signature must verify");
    }

    #[test]
    fn an_unregistered_algorithm_on_the_auth_record_is_refused() {
        // The point of moving the algorithm onto SuspensionAuth. A verifier
        // that supplied its own algorithm would check this signature under a
        // key that may not be the one that produced it, and report the result
        // as authoritative. With the algorithm on the record, an identifier
        // this deployment does not implement is refused outright.
        let now = 1_700_000_000u64;
        let (_sk, p) = signed_suspension_proof(now);
        let stranger = octo_ident::AlgorithmId::derive("not-a-registered-algorithm");
        assert!(
            verify_governance_signature(
                &stranger,
                &p.governance_pubkey,
                &p.recorder_id,
                &p.reason_hash,
                &p.signature,
                now,
            )
            .is_err(),
            "an unregistered algorithm must not be treated as ed25519"
        );
    }

    #[test]
    fn a_genuine_signature_under_its_recorded_algorithm_still_verifies() {
        // The control on the test above: refusing everything would also pass
        // it. A real Ed25519 signature must still verify.
        let now = 1_700_000_000u64;
        let (_sk, p) = signed_suspension_proof(now);
        assert_eq!(
            default_governance_algorithm_id(),
            octo_algo_ed25519::ed25519_algorithm_id()
        );
        assert!(
            verify_governance_signature(
                &default_governance_algorithm_id(),
                &p.governance_pubkey,
                &p.recorder_id,
                &p.reason_hash,
                &p.signature,
                now,
            )
            .is_ok(),
            "a genuine signature must not be refused by the dispatch path"
        );
    }

    /// The vector that tells dispatch apart from a hardcoded Ed25519 verifier.
    ///
    /// Every other vector in this module is blind to the difference, including
    /// the three the dispatch refactor was verified with: `default_governance_algorithm_id`
    /// returns Ed25519, every governance key in the crate is 32 bytes, and a
    /// verifier that ignored its `algorithm_id` argument and hardcoded Ed25519
    /// would pass all of them. Mutation on this site confirmed it.
    ///
    /// A stark-schnorr key is 33 bytes and its signature covers a digest that
    /// embeds those 33 bytes, so neither the key nor the digest can be quietly
    /// reinterpreted as Ed25519. Acceptance therefore came from the algorithm.
    ///
    /// This is also the first vector in this crate to exercise the widened
    /// `&[u8]` key parameter. It could not have existed under `&[u8; 32]`.
    #[test]
    fn a_governance_signature_verifies_under_stark_schnorr() {
        use octo_algo_stark_schnorr::{public_key, sign, Felt};

        octo_algo_ed25519::install().expect("install ed25519");
        octo_algo_stark_schnorr::install().expect("install stark-schnorr");

        let secret = Felt::from_hex_unchecked("0x2f1e3d4c5b6a79880716253443526170");
        let nonce = Felt::from_hex_unchecked("0x13579bdf02468ace");
        let wire = public_key(&secret).expect("derives a public key").to_wire();
        assert_eq!(
            wire.len(),
            33,
            "stark-schnorr keys are 33 bytes, Ed25519 32"
        );

        let now = 1_700_000_000u64;
        let recorder_id = RecorderId::from_u64(42);
        let reason_hash = [0xABu8; 32];

        // The digest embeds the public key, so it is signed over the same 33
        // bytes that are handed to the verifier. Signing a 32-byte projection
        // would pass a digest check while proving nothing about the key path.
        let digest = governance_suspension_digest(&recorder_id, &reason_hash, &wire, now);
        let signature = sign(&secret, &digest, &nonce).expect("sign").to_wire();
        assert_eq!(signature.len(), 64, "stark-schnorr signatures are 64 bytes");

        verify_governance_signature(
            &octo_algo_stark_schnorr::stark_schnorr_algorithm_id(),
            &wire,
            &recorder_id,
            &reason_hash,
            &signature,
            now,
        )
        .expect("a stark-schnorr governance signature must verify through the dispatched path");

        // The control. Without it, a verifier that refused everything would
        // satisfy the assertion above — the same trap the unregistered-algorithm
        // vector has, which is why the pair is kept together.
        assert!(
            verify_governance_signature(
                &octo_algo_ed25519::ed25519_algorithm_id(),
                &wire,
                &recorder_id,
                &reason_hash,
                &signature,
                now,
            )
            .is_err(),
            "a 33-byte key must not verify as ed25519"
        );
    }

    /// The stores must read the algorithm off the record, never assume one.
    /// A grep rather than a behaviour test: both values are Ed25519 today, so
    /// no runtime assertion can tell them apart, but reverting to the
    /// Production code only: every test-only region of `src` removed.
    ///
    /// **Not a cut at the first `#[cfg(test)]`.** That attribute also appears on
    /// single items — a test-only accessor, say — so cutting there hides every
    /// construct below it. This is the same trap the octo-cli security-regression
    /// suite had, where one method-level accessor hid 400 lines of
    /// octo-settlement-core from a scan that reported green.
    ///
    /// The two cannot share a helper: an integration-test binary cannot see
    /// another crate's test items, and a test-only helper has no business in
    /// production source. The rule is the same in both places; only the copy is
    /// duplicated.
    fn production_region(src: &str) -> String {
        const MARKER: &str = "#[cfg(test)]";
        const TEST_MOD: &str = "mod tests";
        let mut out = String::with_capacity(src.len());
        let mut rest = src;
        loop {
            let marked = rest.find(MARKER);
            let named = rest.find(TEST_MOD).filter(|i| {
                !rest[i + TEST_MOD.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            });
            let (at, skip) = match (marked, named) {
                (Some(x), Some(y)) if x <= y => (x, MARKER.len()),
                (Some(_), Some(y)) => (y, TEST_MOD.len()),
                (Some(x), None) => (x, MARKER.len()),
                (None, Some(y)) => (y, TEST_MOD.len()),
                (None, None) => break,
            };
            let (head, tail) = rest.split_at(at);
            out.push_str(head);
            let after = &tail[skip..];

            let brace = after.find('{');
            let semi = after.find(';');
            let is_block = match (brace, semi) {
                (Some(b), Some(s)) => b < s,
                (Some(_), None) => true,
                _ => false,
            };
            let consumed = if is_block {
                let mut depth = 0i32;
                let mut consumed = 0usize;
                for (i, c) in after.char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                consumed = i + c.len_utf8();
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                consumed
            } else {
                semi.or_else(|| after.find('\n'))
                    .map_or(after.len(), |e| e + 1)
            };
            rest = &after[consumed..];
        }
        out.push_str(rest);
        out
    }

    /// assumption is the exact regression this guards.
    #[test]
    fn the_stores_never_assume_the_governance_algorithm() {
        for (store, label) in [
            ("src/store/memory.rs", "memory"),
            ("src/store/stoolap.rs", "stoolap"),
        ] {
            let src = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(store),
            )
            .unwrap_or_else(|e| panic!("read {store}: {e}"));
            // Production region only. A test fixture that *constructs* a
            // record legitimately stamps it with the mint-time default —
            // that is what the default is for. What must never happen is
            // production code substituting the default for the algorithm the
            // record names, which is what this asserts.
            let production = production_region(&src);
            assert!(
                !production.contains("default_governance_algorithm_id()"),
                "{label} store assumes the governance algorithm instead of \
                 reading it from SuspensionAuth. A record naming an \
                 unregistered algorithm would then be verified as Ed25519."
            );
            assert!(
                src.contains("&auth.governance_algorithm_id,"),
                "{label} store must dispatch on the algorithm carried by the \
                 record it was handed"
            );
        }
    }

    /// The regression itself. Before C-4 every one of these verified, because
    /// the `signature` field was never read: a proof could suspend or slash an
    /// arbitrary recorder with no key material at all.
    #[test]
    fn forged_suspension_proofs_are_rejected() {
        let now = 1_700_000_000u64;
        let (sk, valid) = signed_suspension_proof(now);
        let verify = |p: &GovernanceProof, now: u64| {
            verify_governance_signature(
                &default_governance_algorithm_id(),
                &p.governance_pubkey,
                &p.recorder_id,
                &p.reason_hash,
                &p.signature,
                now,
            )
        };

        // 1. The all-zero signature the pre-C-4 tests passed with.
        let mut zeroed = valid.clone();
        zeroed.signature = vec![0u8; 64];
        assert!(verify(&zeroed, now).is_err(), "zero signature accepted");

        // 2. Empty and wrong-length blobs must error, not panic.
        for bad in [vec![], vec![0u8; 63], vec![0u8; 65], vec![0u8; 96]] {
            let mut p = valid.clone();
            p.signature = bad.clone();
            assert!(verify(&p, now).is_err(), "len {} accepted", bad.len());
        }

        // 3. A valid signature, replayed against a different recorder — the
        //    authorization-confusion case: proof issued for A must not
        //    suspend B.
        let mut other_recorder = valid.clone();
        other_recorder.recorder_id = RecorderId::from_u64(43);
        assert!(
            verify(&other_recorder, now).is_err(),
            "proof issued for recorder 42 authorized recorder 43"
        );

        // 4. A different reason than the one signed.
        let mut other_reason = valid.clone();
        other_reason.reason_hash = [0xCD; 32];
        assert!(verify(&other_reason, now).is_err(), "reason rebound");

        // 5. A different timestamp (replay at a later now_unix).
        assert!(
            verify(&valid, now + 1).is_err(),
            "proof replayed at a later now_unix"
        );

        // 6. The right signature, but the pubkey swapped to a different
        //    officer — the signature does not verify under the other key.
        let other_sk = SigningKey::from_bytes(&[9u8; 32]);
        let mut swapped = valid.clone();
        swapped.governance_pubkey = other_sk.verifying_key().to_bytes().to_vec();
        assert!(verify(&swapped, now).is_err(), "pubkey swapped");

        // 7. A zero pubkey is rejected even with a real signature over the
        //    matching digest.
        let zero_pk = [0u8; 32];
        let digest =
            governance_suspension_digest(&valid.recorder_id, &valid.reason_hash, &zero_pk, now);
        let mut zeroed_pk = valid.clone();
        zeroed_pk.governance_pubkey = zero_pk.to_vec();
        zeroed_pk.signature = sk.sign(&digest).to_bytes().to_vec();
        assert!(verify(&zeroed_pk, now).is_err(), "zero pubkey accepted");
    }

    #[test]
    fn suspension_preimage_is_byte_pinned() {
        // Field-order contract, mirroring the slash preimage's pin.
        let now = 1_700_000_000u64;
        let pk = [7u8; 32];
        let pre = governance_suspension_preimage(&RecorderId::from_u64(42), &[0xAB; 32], &pk, now);
        let domain = crate::constants::BLAKE3_REPUTATION_SUSPENSION_DOMAIN;
        assert_eq!(pre.len(), domain.len() + 8 + 32 + 32 + 8);
        assert_eq!(&pre[..domain.len()], domain);
        let off = domain.len();
        assert_eq!(&pre[off..off + 8], &42u64.to_be_bytes());
        assert_eq!(&pre[off + 8..off + 40], &[0xAB; 32]);
        assert_eq!(&pre[off + 40..off + 72], &pk);
        assert_eq!(&pre[off + 72..off + 80], &now.to_be_bytes());
    }

    #[test]
    fn every_signed_field_changes_the_suspension_digest() {
        let now = 1_700_000_000u64;
        let pk = [7u8; 32];
        let base = governance_suspension_digest(&RecorderId::from_u64(42), &[0xAB; 32], &pk, now);
        assert_ne!(
            governance_suspension_digest(&RecorderId::from_u64(43), &[0xAB; 32], &pk, now),
            base
        );
        assert_ne!(
            governance_suspension_digest(&RecorderId::from_u64(42), &[0xCD; 32], &pk, now),
            base
        );
        assert_ne!(
            governance_suspension_digest(&RecorderId::from_u64(42), &[0xAB; 32], &[8u8; 32], now),
            base
        );
        assert_ne!(
            governance_suspension_digest(&RecorderId::from_u64(42), &[0xAB; 32], &pk, now + 1),
            base
        );
    }
}
