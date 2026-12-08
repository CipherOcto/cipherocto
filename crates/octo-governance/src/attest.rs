//! `octo_governance::attest` — attestation append path
//! (RFC-0011-g §7.4 Substrate `[ADD]`).
//!
//! ## Substrate surface
//!
//! Public items re-exported by `octo-governance`:
//!
//! - [`AttestationLog`] — append-only ledger keyed by
//!   `attestation_id = BLAKE3-256(canonical_ser(envelope))`
//!   per RFC-0011-g §Substrate `[ADD]`. In-memory for Phase 2;
//!   persistence substrate lands in a follow-on mission.
//! - [`EnvelopeSigner`] — abstraction over the HSM-bound
//!   signing primitive; CLI calls through
//!   `octo-wallet::sign_envelope` (Layer A RFC-frozen) without
//!   holding private-key material locally. The trait is defined
//!   here so the substrate does not need to depend on
//!   `octo-wallet` directly (Layer B independence).
//! - [`attest_v2`] — `pub fn attest_v2(...) -> Result<AttestationReceipt,
//!   GovernanceError>` per RFC-0011-g §7.4 stateless substrate
//!   signature. The pre-session `attest` was removed: it built the
//!   canonical envelope byte-for-byte identically, so any fix to one
//!   would have silently diverged from the other.
//!
//! ## Layer discipline
//!
//! This module is **Layer B (RFC-driven additive only)**. It
//! depends on Layer A primitives (`octo-governance-core` for
//! canonical types; `blake3` for BLAKE3-256 PK computation;
//! `thiserror` for the substrate-specific errors). No storage
//! IO, no clock, no randomness.
//!
//! ## Prereq gate (RFC-0011-g §Compatibility Mixed-Version)
//!
//! The `attest_v2` function returns
//! `GovernanceError::PrereqNotAccepted { rfc_ref }` until
//! `RFC-0855p-d` reaches Accepted. The CLI surfaces this as
//! `OctoCliError::PrereqNotAccepted` (exit 38) per RFC-0011-g
//! §Error Handling.

use std::collections::BTreeMap;
use std::sync::Mutex;

use blake3::Hasher;
use octo_governance_core::{AttestationDidMigration, AttestationReceipt, GovernanceError};
use serde::{Deserialize, Serialize};

use crate::session::GovernanceSession;

/// Trait abstraction over the HSM-bound signing primitive used
/// by `attest_v2` and `vote_v2`. The CLI implements this trait over
/// the operator's `IdentityKey` so the substrate does not depend on
/// `octo-wallet` directly.
///
/// Per RFC-0011-g §Redaction, the signer sees the BLAKE3-256
/// canonical envelope bytes only (raw evidence bytes NEVER
/// reach the signer).
///
/// # Why this is not called `CapabilitySigner`
///
/// It was, and that was the hazard. `octo_cap_macaroon` has its own
/// `CapabilitySigner` with a genuinely different contract — it signs
/// capability holder messages and returns a public key — so an
/// implementor grepping for `CapabilitySigner` found two unrelated
/// traits and had to work out which one they were holding. Worse, the
/// missing `did()` method on this one is exactly what allowed
/// `vote_v2` to accept a signer attribution the key never confirmed
/// (mission `0009-e9`), and the weak copy is what made that invisible.
///
/// The two are not mergeable: this trait signs opaque envelopes and has
/// no public key, while the macaroon one is the capability substrate's
/// signer abstraction and needs one. The name now states what it does —
/// it signs envelopes — which also reads as the contrast it is.
pub trait EnvelopeSigner {
    /// Sign the canonical envelope bytes. Returns the 64-byte
    /// Ed25519 signature. Failures bubble up to the substrate
    /// as `GovernanceError::Internal`.
    fn sign_envelope(&self, envelope_bytes: &[u8]) -> Result<[u8; 64], String>;

    /// The canonical DID this signer signs as.
    ///
    /// Required, with no default. This is the substrate's only route to
    /// learning who signed: without it the caller supplies the attribution
    /// and the substrate records it on trust, which is how
    /// [`attest_v2`] and [`vote_v2`] ended up able to attribute an envelope
    /// to a DID the signing key never confirmed. See mission `0009-e9`.
    ///
    /// Implementors MUST return the substrate-derived canonical form, not a
    /// CLI-side derivation of the caller's choosing.
    fn did(&self) -> String;
}

/// TypedDiscriminator for the attestation kind per RFC-0011-g
/// §Attestation Kind Resolution +
/// `docs/architecture/design-principles.md` §Extension over enumeration.
/// Resolution is via a static registry seeded by the substrate
/// at startup; unknown kinds fail-closed with
/// `GovernanceError::UnknownAttestationKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttestationKind {
    /// `route-quality:uptime-30d` — peer uptime attestation
    /// (canonical kind seeded by the substrate at startup).
    RouteQualityUptime30d,
}

/// Resolution result for the `kind_ref` → `AttestationKind`
/// mapping. `Unsupported` = known discriminator space but not
/// registered for this build; `Unknown` = novel kind_ref that
/// is not in the discriminator space at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttestationKindResolution {
    /// Resolved to a known `AttestationKind`.
    Known(AttestationKind),
}

/// Resolve a `kind_ref` string against the substrate registry.
/// Unknown values fail-closed with
/// `GovernanceError::UnknownAttestationKind { kind_ref }` per
/// RFC-0011-g §Attestation Kind Resolution +
/// `docs/architecture/design-principles.md` §Extension over enumeration.
fn resolve_kind(kind_ref: &str) -> Result<AttestationKind, GovernanceError> {
    match kind_ref {
        "route-quality:uptime-30d" => Ok(AttestationKind::RouteQualityUptime30d),
        other => Err(GovernanceError::UnknownAttestationKind {
            kind_ref: other.to_string(),
        }),
    }
}

/// Compute `BLAKE3-256(bytes)` returning a 32-byte array. The
/// canonical envelope PK is `BLAKE3-256(canonical_ser(envelope))`
/// per RFC-0011-g §Substrate `[ADD]`.
#[must_use]
pub fn blake3_256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Hasher::new();
    hasher.update(bytes);
    let out = hasher.finalize();
    let mut pk = [0u8; 32];
    pk.copy_from_slice(out.as_bytes());
    pk
}

/// Append-only attestation ledger keyed by
/// `attestation_id = BLAKE3-256(canonical_ser(envelope))`. The
/// PK uniqueness property is enforced at insert time: a
/// duplicate `attestation_id` returns
/// `GovernanceError::DuplicateAttestation` and the ledger
/// state is unchanged.
///
/// In-memory only for Phase 2 (matches the in-memory pattern
/// used by `OctoGovernanceSnapshotCache`); the Stoolap-backed
/// persistence layer lands as a follow-on mission.
#[derive(Debug, Default)]
pub struct AttestationLog {
    /// PK → receipt map.
    entries: Mutex<BTreeMap<[u8; 32], AttestationReceipt>>,
}

impl AttestationLog {
    /// Construct an empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a receipt by its PK. Translates mutex poison to
    /// `GovernanceError::Internal` for substrate fail-closed
    /// invariant — substrate never panics through the CLI chain.
    pub fn get(
        &self,
        attestation_id: &[u8; 32],
    ) -> Result<Option<AttestationReceipt>, GovernanceError> {
        self.entries
            .lock()
            .map_err(|e| GovernanceError::Internal {
                reason: format!("attestation log mutex poisoned: {e}"),
            })
            .map(|entries| entries.get(attestation_id).cloned())
    }

    /// Number of entries currently in the ledger (diagnostic).
    /// Translates mutex poison to `GovernanceError::Internal`.
    pub fn len(&self) -> Result<usize, GovernanceError> {
        self.entries
            .lock()
            .map_err(|e| GovernanceError::Internal {
                reason: format!("attestation log mutex poisoned: {e}"),
            })
            .map(|entries| entries.len())
    }

    /// `true` if the ledger holds zero entries. Translates
    /// mutex poison to `GovernanceError::Internal`.
    pub fn is_empty(&self) -> Result<bool, GovernanceError> {
        self.len().map(|n| n == 0)
    }

    /// Append a receipt to the ledger. Returns
    /// `Err(GovernanceError::DuplicateAttestation)` if the PK
    /// already exists; the ledger state is unchanged on error.
    /// Translates mutex poison to `GovernanceError::Internal`.
    pub fn append(&self, receipt: AttestationReceipt) -> Result<(), GovernanceError> {
        let mut entries = self.entries.lock().map_err(|e| GovernanceError::Internal {
            reason: format!("attestation log mutex poisoned: {e}"),
        })?;
        let pk = receipt.attestation_id;
        if entries.contains_key(&pk) {
            return Err(GovernanceError::DuplicateAttestation { attestation_id: pk });
        }
        entries.insert(pk, receipt);
        Ok(())
    }
}

/// The canonical envelope bytes of an attestation.
///
/// `subject_did || 0x00 || kind_ref || 0x00 || evidence_hash ||
/// signer_did || 0x00 || expires_at_unix_be || 0x00 ||
/// snapshot_id || 0x00 || allow_stale_bool`.
///
/// A **function** rather than an inline block, because the old-to-new
/// mapping needs the envelope built over the *old* spellings as well
/// as over the new ones, and two hand-written copies of a byte layout
/// are two chances to spell it differently. The address a pre-migration
/// ledger holds is the hash of the old layout, so the old layout has
/// to be the same layout.
#[allow(clippy::too_many_arguments)]
fn attestation_envelope(
    subject_did: &str,
    kind_ref: &str,
    evidence_hash: &[u8; 32],
    signer_did: &str,
    expires_at_unix: Option<u64>,
    snapshot_id: Option<&[u8; 32]>,
    allow_stale: bool,
) -> Vec<u8> {
    let mut envelope: Vec<u8> = Vec::new();
    envelope.extend_from_slice(subject_did.as_bytes());
    envelope.push(0x00);
    envelope.extend_from_slice(kind_ref.as_bytes());
    envelope.push(0x00);
    envelope.extend_from_slice(evidence_hash);
    envelope.extend_from_slice(signer_did.as_bytes());
    envelope.push(0x00);
    if let Some(exp) = expires_at_unix {
        envelope.extend_from_slice(&exp.to_be_bytes());
    }
    envelope.push(0x00);
    if let Some(snap) = snapshot_id {
        envelope.extend_from_slice(snap);
    }
    envelope.push(0x00);
    envelope.push(u8::from(allow_stale));
    envelope
}

/// The canonical identity form of a DID, for the attestation envelope
/// (RFC-0873 Rule F10).
///
/// A **legacy hex** spelling re-mints by A2: the hex form carries the
/// key in its payload, so the canonical DID follows from it without a
/// key source. A canonical spelling is returned unchanged. Anything
/// else — a scoped DID, a signature-form DID that A2 cannot
/// distinguish from a canonical one, a string that is not a DID at all
/// — is returned **exactly as it is**: this boundary holds only the
/// string, so it treats such a value as unverified (Rule F8) rather
/// than guessing a form for it.
fn canonicalize_attestation_did(did: &str) -> Result<String, GovernanceError> {
    // The tree's own vocabulary, not a second copy of the shape rules:
    // `parse_identity_did` reads a DID by shape (RFC-0874 §A2), re-mints
    // the retired hex spellings by the key they carry, and leaves the
    // canonical and signature forms alone.
    //
    // The two refusals are told apart, because they mean different
    // things:
    //
    // - the **retired base32** spelling is refused outright. It is an
    //   identity form that this tree has retired, so recording it in an
    //   attestation envelope would put a dead spelling into a content
    //   address.
    // - a value that is not an identity form at all is left exactly as
    //   it is. An attestation's subject may be a scoped DID, and this
    //   boundary holds only the string, so it treats such a value as
    //   unverified (Rule F8) rather than guessing a form for it.
    match octo_ident::did_forms::parse_identity_did(did) {
        Ok(canonical) => Ok(canonical.as_str().to_owned()),
        Err(octo_ident::DidError::LegacyFormExpired) => Err(GovernanceError::InvalidArgument {
            reason: format!(
                "{did}: the retired base32 spelling must not be recorded in an attestation \
                     envelope"
            ),
        }),
        Err(_) => Ok(did.to_owned()),
    }
}

/// The signer DID must be an **identity form**.
///
/// The subject and the signer are not the same kind of field. A subject
/// may be a scoped DID — "did:octo:subgroup:alice" is a legitimate
/// subject — so the subject is left exactly as supplied when the
/// vocabulary does not read it as an identity (Rule F8: this boundary
/// holds only the string, so it treats such a value as unverified
/// rather than guessing a form for it).
///
/// The **signer** is different: `AttestationReceipt.signer_did` is the
/// attester's identity, and it is hashed into the envelope's content
/// address. A value the vocabulary does not read as an identity form
/// must not be recorded there (RFC-0873 Rule F1: an identity field
/// carries the canonical DID). The wallet's own fallback for a
/// non-32-byte key (RFC-0873 A1.1) is exactly such a value: it has no
/// identity form, so it is refused here with a diagnostic instead of
/// being written into a content address.
fn canonicalize_signer_did(did: &str) -> Result<String, GovernanceError> {
    match octo_ident::did_forms::parse_identity_did(did) {
        Ok(canonical) => Ok(canonical.as_str().to_owned()),
        Err(e) => Err(GovernanceError::InvalidArgument {
            reason: format!(
                "{did}: the signer DID is not a recognized identity form ({e}), so it cannot be \
                 recorded as the attester's identity (RFC-0873 Rule F1)"
            ),
        }),
    }
}

/// Sub-group attestation prereq gate (RFC-0855p-d). Until
/// `RFC-0855p-d` reaches Accepted, any subject DID prefixed
/// `did:octo:subgroup:` fails-closed with
/// `GovernanceError::PrereqNotAccepted { rfc_ref: "RFC-0855p-d"
/// }`. Per RFC-0011-g §Implementation Phases, the gate is
/// enforced at substrate time (not CLI) so the substrate is
/// fail-closed regardless of which CLI surface invokes it.
fn prereq_attest_subgroup_check(subject_did: &str) -> Result<(), GovernanceError> {
    // Subgroup-DID prefix detection per RFC-0855p-d §3.2.
    if subject_did.starts_with("did:octo:subgroup:") {
        return Err(GovernanceError::PrereqNotAccepted {
            rfc_ref: "RFC-0855p-d".to_string(),
        });
    }
    Ok(())
}

/// Append a new attestation to the ledger per RFC-0011-g §7.4
/// stateless substrate signature.
///
/// ## Substrate surface (new)
///
/// - `session` — caller-owned `GovernanceSession` carrying the
///   attestation ledger + clock + active DID. The signer is
///   passed explicitly per RFC §7.4 because attest uses the
///   `signer` for the *attesting* identity, which may differ
///   from the session's `active_did` (the attesting operator
///   and the subject are different roles per RFC §Roles and
///   Authorities).
/// - `subject_did` — DID being attested about.
/// - `kind_ref` — TypedDiscriminator string (resolved via
///   [`resolve_kind`]).
/// - `evidence` / `evidence_hash` — XOR invariant: exactly one
///   of the two must be supplied.
/// - `expires_at_unix` — optional attestation expiry timestamp.
/// - `snapshot_id` — optional governance-snapshot pin.
/// - `allow_stale` — when `true`, records
///   `overrode_staleness_at_unix` on the receipt.
///
/// The canonical envelope bytes are
/// `subject_did || 0x00 || kind_ref || 0x00 || evidence_hash ||
/// signer_did || 0x00 || expires_at_unix_be || 0x00 ||
/// snapshot_id || 0x00 || allow_stale_bool`. The PK is
/// `BLAKE3-256` of those bytes; `AttestationReceipt.attestation_id`
/// is set to the PK.
///
/// Returns `GovernanceError::UnknownAttestationKind` for
/// unrecognized `kind_ref`; `GovernanceError::PrereqNotAccepted`
/// for sub-group subjects until `RFC-0855p-d` reaches Accepted;
/// `GovernanceError::InvalidArgument` for evidence XOR
/// violations; `GovernanceError::Internal` for signer failures.
#[allow(clippy::too_many_arguments)]
pub fn attest_v2(
    session: &GovernanceSession,
    subject_did: &str,
    kind_ref: &str,
    evidence: Option<&[u8]>,
    evidence_hash: Option<[u8; 32]>,
    expires_at_unix: Option<u64>,
    snapshot_id: Option<&[u8; 32]>,
    allow_stale: bool,
    signer: &dyn EnvelopeSigner,
) -> Result<AttestationReceipt, GovernanceError> {
    let appended_at_unix = session.now_unix();

    // The attribution comes off the signer, never off the caller. This
    // parameter used to be passed in and recorded on trust, which meant a
    // caller could name any DID as the attester regardless of which key
    // actually signed (mission `0009-e9`).
    let signer_did_raw = signer.did();

    prereq_attest_subgroup_check(subject_did)?;

    // RFC-0873 Rule F10: the DIDs the envelope names are rewritten to
    // the canonical identity form **before** the envelope is hashed,
    // because they are inside it. A legacy hex spelling re-mints by A2
    // — the hex form carries the key, so no key source is needed. A
    // DID that is not a recognized identity form is left exactly as it
    // is: this boundary holds only the string, so it treats such a
    // value as unverified (Rule F8) rather than guessing a form for
    // it.
    let subject_did_canonical = canonicalize_attestation_did(subject_did)?;
    // The signer is an identity field, so it is held to the identity
    // rule and not the subject's permissive rule.
    let signer_did_canonical = canonicalize_signer_did(&signer_did_raw)?;
    let subject_moved = subject_did_canonical != subject_did;
    let signer_moved = signer_did_canonical != signer_did_raw;

    let _kind = resolve_kind(kind_ref)?;

    let computed_evidence_hash = match (evidence, evidence_hash) {
        (Some(bytes), None) => blake3_256(bytes),
        (None, Some(hash)) => hash,
        (Some(_), Some(_)) => {
            return Err(GovernanceError::InvalidArgument {
                reason: "exactly one of `evidence` and `evidence_hash` must be supplied"
                    .to_string(),
            });
        }
        (None, None) => {
            return Err(GovernanceError::InvalidArgument {
                reason: "one of `evidence` or `evidence_hash` must be supplied".to_string(),
            });
        }
    };

    let envelope = attestation_envelope(
        &subject_did_canonical,
        kind_ref,
        &computed_evidence_hash,
        &signer_did_canonical,
        expires_at_unix,
        snapshot_id,
        allow_stale,
    );

    let attestation_id = blake3_256(&envelope);

    // The old-to-new mapping (RFC-0873 Rule F10). It is recorded when
    // something moved, and it carries the **old** content address: the
    // address the envelope had while it still named the old spelling
    // is the key a pre-migration ledger holds the row under.
    let did_migration = if subject_moved || signer_moved {
        let old_envelope = attestation_envelope(
            subject_did,
            kind_ref,
            &computed_evidence_hash,
            &signer_did_raw,
            expires_at_unix,
            snapshot_id,
            allow_stale,
        );
        Some(AttestationDidMigration {
            subject_did_before: subject_moved.then(|| subject_did.to_string()),
            subject_did_after: subject_did_canonical.clone(),
            signer_did_before: signer_moved.then(|| signer_did_raw.clone()),
            signer_did_after: signer_did_canonical.clone(),
            attestation_id_before: Some(blake3_256(&old_envelope)),
        })
    } else {
        None
    };

    let _signature = signer
        .sign_envelope(&envelope)
        .map_err(|reason| GovernanceError::Internal { reason })?;

    let receipt = AttestationReceipt {
        attestation_id,
        subject_did: subject_did_canonical.clone(),
        kind_ref: kind_ref.to_string(),
        signer_did: signer_did_canonical.clone(),
        evidence_hash: computed_evidence_hash,
        expires_at_unix,
        appended_at_unix,
        overrode_staleness_at_unix: if allow_stale {
            Some(appended_at_unix)
        } else {
            None
        },
        did_migration,
    };
    session.attestation_log().append(receipt.clone())?;
    Ok(receipt)
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    //! Substrate-faithful tests for the attestation append path.
    //!
    //! Test vector coverage:
    //! - A1: happy-path append returns receipt + populates ledger
    //! - A2: duplicate attestation_id rejected (append-only invariant)
    //! - A3: unknown kind_ref rejected (TypedDiscriminator fail-closed)
    //! - A4: sub-group subject DID gated (prereq RFC-0855p-d)
    //! - A5: evidence XOR evidence_hash invariant (both → error)
    //! - A6: neither evidence nor evidence_hash supplied (error)
    //! - A7: allow_stale=true records overrode_staleness_at_unix
    //! - A8: ledger len/get roundtrip

    use super::*;
    use std::sync::Arc;

    /// Test `EnvelopeSigner` impl that records the envelope it
    /// was asked to sign and returns a fixed 64-byte signature.
    struct FixedSigner {
        signature: [u8; 64],
    }

    impl FixedSigner {
        fn new() -> Self {
            Self {
                signature: [0xAB; 64],
            }
        }
    }

    impl EnvelopeSigner for FixedSigner {
        fn sign_envelope(&self, _envelope_bytes: &[u8]) -> Result<[u8; 64], String> {
            Ok(self.signature)
        }

        /// Reports the DID the tests assert the receipt carries. The
        /// substrate now reads the attribution off the signer rather than
        /// taking it from the caller (mission `0009-e9`), so a fixture that
        /// did not implement this would fail every happy-path vector for a
        /// reason unrelated to what those vectors test.
        fn did(&self) -> String {
            signer_did().to_string()
        }
    }

    fn subject_did() -> &'static str {
        "did:octo:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK"
    }

    /// The signer's DID — the canonical DID of a fixed key.
    ///
    /// The signer DID is an **identity field** (it is hashed into the
    /// envelope's content address), so RFC-0873 Rule F1 holds it to the
    /// identity rule: the attestation refuses a signer DID the
    /// vocabulary does not read as an identity form. The fixture is
    /// therefore a real canonical DID, not a made-up string.
    fn signer_did() -> &'static str {
        "did:octo:zDfY6ZwH3485pkN7zswbPMPkSfeufzvwzxf4wBYaxp3DC"
    }

    // These five vectors cover behaviour `attest_v2` did not otherwise
    // exercise. The happy path, unknown-kind refusal and XOR invariant that
    // the pre-session `attest` also carried are already covered by
    // `attest_a9` / `attest_a10` / `attest_a11` and are deliberately NOT
    // duplicated here: two vectors for one behaviour is one too many, and
    // the second one goes stale silently when the first is edited.

    #[test]
    fn attest_a14_duplicate_attestation_id_rejected() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let first = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            Some(1_900_000_000),
            Some(&[0xCD; 32]),
            false,
            &*signer,
        )
        .expect("first append should succeed");
        // Same envelope → same PK → duplicate. The clock is not part of
        // the canonical envelope, so a session-scoped clock produces the
        // same PK on the second call as a per-call timestamp would.
        let err = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            Some(1_900_000_000),
            Some(&[0xCD; 32]),
            false,
            &*signer,
        )
        .expect_err("duplicate attestation_id must error");
        match err {
            GovernanceError::DuplicateAttestation { attestation_id } => {
                assert_eq!(attestation_id, first.attestation_id);
            }
            other => panic!("expected DuplicateAttestation, got {other:?}"),
        }
        // Ledger state unchanged after error (still exactly 1 entry).
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 1);
    }

    #[test]
    fn attest_a15_subgroup_subject_did_gated() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let err = attest_v2(
            &session,
            "did:octo:subgroup:abc123",
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect_err("subgroup subject DID must fail-closed until RFC-0855p-d accepted");
        match err {
            GovernanceError::PrereqNotAccepted { rfc_ref } => {
                assert_eq!(rfc_ref, "RFC-0855p-d");
            }
            other => panic!("expected PrereqNotAccepted, got {other:?}"),
        }
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 0);
    }

    #[test]
    fn attest_a16_neither_evidence_nor_hash_supplied() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let err = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            None,
            None,
            None,
            false,
            &*signer,
        )
        .expect_err("missing both evidence and evidence_hash must error");
        match err {
            GovernanceError::InvalidArgument { reason } => assert!(
                reason.contains("one of"),
                "reason should describe required-field invariant: {reason}"
            ),
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 0);
    }

    #[test]
    fn attest_a17_allow_stale_records_overrode_staleness() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let receipt = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            Some(1_900_000_000),
            None,
            true,
            &*signer,
        )
        .expect("allow_stale=true should still succeed");
        // The override is stamped from the session clock, so this also
        // pins that the v2 path reads the clock from the session rather
        // than from a caller argument.
        assert_eq!(receipt.overrode_staleness_at_unix, Some(1_700_000_000));
    }

    #[test]
    fn attest_a18_evidence_bytes_hash_to_supplied_hash() {
        // When only evidence is supplied the substrate computes
        // BLAKE3-256(evidence) and stamps it onto the receipt.
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let evidence: &[u8] = b"route-quality measurements for may 2026";
        let r1 = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            Some(evidence),
            None,
            None,
            None,
            false,
            &*signer,
        )
        .expect("evidence-only path should succeed");
        assert_eq!(r1.evidence_hash, blake3_256(evidence));
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 1);
        assert_eq!(
            session
                .attestation_log()
                .get(&r1.attestation_id)
                .expect("unpoisoned")
                .as_ref(),
            Some(&r1)
        );
    }

    // ---- attest_v2 tests (RFC §7.4 stateless caller-owned session) ----

    fn attest_session_with_signer(
        did: &str,
        clock_unix: u64,
    ) -> (GovernanceSession, Arc<FixedSigner>) {
        let signer = Arc::new(FixedSigner::new());
        // `clock_unix` is seconds, the unit this substrate's receipt fields
        // carry; the canonical clock speaks milliseconds.
        let session = GovernanceSession::new(
            did,
            Arc::new(octo_time::wall::ManualClock::new(clock_unix * 1_000)),
        );
        (session, signer)
    }

    /// RFC-0873 Rule F10: the DIDs the envelope names are rewritten to
    /// the canonical identity form **before** the envelope is hashed,
    /// because they are inside it. A legacy hex spelling re-mints by A2.
    #[test]
    fn a_legacy_hex_did_in_the_envelope_is_rewritten_before_the_hash() {
        let key = [0x21u8; 32];
        let legacy = octo_ident::did_forms::legacy_unmarked_hex_did_from_key(&key);
        let canonical = octo_ident::did_forms::canonical_did_from_key(&key).to_string();

        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let receipt = attest_v2(
            &session,
            &legacy,
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect("attest");

        assert_eq!(
            receipt.subject_did, canonical,
            "the receipt carries the canonical DID, not the legacy spelling"
        );

        let migration = receipt
            .did_migration
            .as_ref()
            .expect("the move is recorded");
        assert_eq!(
            migration.subject_did_before.as_deref(),
            Some(legacy.as_str()),
            "the mapping records the spelling before the rewrite"
        );
        assert_eq!(
            migration.subject_did_after, canonical,
            "and the spelling after it"
        );
        let before = migration
            .attestation_id_before
            .expect("the address before the rewrite is recorded");
        assert_ne!(
            before, receipt.attestation_id,
            "the address moved with the DID it names — that is why the mapping exists"
        );
        assert!(
            migration.signer_did_before.is_none(),
            "the signer DID was already canonical, so it did not move"
        );
    }

    /// The content address moves with the DID it names. Two attestations
    /// that differ only in the spelling of one DID have two content
    /// addresses, and the address of the canonical form is the one the
    /// canonical envelope hashes to.
    #[test]
    fn the_content_address_moves_with_the_did_it_names() {
        let key = [0x31u8; 32];
        let legacy = octo_ident::did_forms::legacy_unmarked_hex_did_from_key(&key);
        let canonical = octo_ident::did_forms::canonical_did_from_key(&key).to_string();

        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let over_legacy = attest_v2(
            &session,
            &legacy,
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect("attest over the legacy spelling");
        // The second attestation is refused as a **duplicate**: the
        // canonicalization made the two spellings one envelope, so the
        // second one hashes to the address the first already holds. That
        // refusal is the proof — one identity spelled two ways is one
        // attestation, not two.
        let second = attest_v2(
            &session,
            &canonical,
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        );

        match second {
            Err(GovernanceError::DuplicateAttestation { attestation_id }) => assert_eq!(
                attestation_id, over_legacy.attestation_id,
                "the duplicate is refused under the address the first attestation holds"
            ),
            other => panic!("expected DuplicateAttestation, got {other:?}"),
        }
        assert_eq!(
            over_legacy.subject_did, canonical,
            "the first attestation carries the canonical DID"
        );
    }

    /// A DID that is not a recognized identity form is left exactly as
    /// it is: this boundary holds only the string, so it treats such a
    /// value as unverified (RFC-0873 Rule F8) rather than guessing a
    /// form for it.
    #[test]
    fn a_did_that_is_not_an_identity_form_is_left_untouched() {
        let scoped = "did:octo:peer:alice";
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let receipt = attest_v2(
            &session,
            scoped,
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect("attest");

        assert_eq!(
            receipt.subject_did, scoped,
            "a scoped DID is not an identity form, so nothing is rewritten"
        );
        assert!(
            receipt.did_migration.is_none(),
            "nothing moved, so no mapping is recorded"
        );
    }

    /// The retired base32 spelling is **refused**, and the ledger is
    /// untouched by the refusal.
    ///
    /// The base32 spelling is an identity form this tree has retired:
    /// recording it in an attestation envelope would put a dead spelling
    /// into the envelope's content address. The refusal happens **before**
    /// the append, so no record is written — a refusal that still left a
    /// record behind would be a half-applied write.
    #[test]
    fn the_retired_base32_spelling_is_refused_and_the_ledger_is_untouched() {
        // A base32 payload of 52 characters whose last character is `a`
        // — the shape RFC-0874 §A2 pins.
        let retired = format!("did:octo:b{}", "a".repeat(52));
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let before = session
            .attestation_log()
            .len()
            .expect("the log is readable");

        let err = attest_v2(
            &session,
            &retired,
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect_err("the retired spelling is refused");

        assert!(
            format!("{err:?}").contains("base32"),
            "the refusal names the retired spelling: {err:?}"
        );
        assert_eq!(
            session
                .attestation_log()
                .len()
                .expect("the log is readable"),
            before,
            "a refused attestation writes no record: the refusal happens before the append"
        );
    }

    /// A **signer** DID that is not a recognized identity form is
    /// refused.
    ///
    /// The subject may be a scoped DID — a legitimate subject — but the
    /// signer is the attester's *identity*, and it is hashed into the
    /// envelope's content address (RFC-0873 Rule F1). The wallet's own
    /// fallback for a non-32-byte key (RFC-0873 A1.1) is exactly such a
    /// value, and it must not be written into an identity field.
    #[test]
    fn a_signer_did_that_is_not_an_identity_form_is_refused() {
        struct ScopedSigner;
        impl EnvelopeSigner for ScopedSigner {
            fn sign_envelope(&self, _envelope_bytes: &[u8]) -> Result<[u8; 64], String> {
                Ok([0x11; 64])
            }
            fn did(&self) -> String {
                "did:octo:peer:alice".to_owned()
            }
        }

        let (session, _) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let before = session
            .attestation_log()
            .len()
            .expect("the log is readable");

        let err = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &ScopedSigner,
        )
        .expect_err("a signer DID that is not an identity form is refused");

        assert!(
            format!("{err:?}").contains("signer DID"),
            "the refusal names the signer: {err:?}"
        );
        assert_eq!(
            session
                .attestation_log()
                .len()
                .expect("the log is readable"),
            before,
            "the refusal writes no record"
        );
    }

    #[test]
    fn attest_a9_session_happy_path_records_receipt() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let receipt = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            Some(b"uptime measurements"),
            None,
            Some(1_900_000_000),
            None,
            false,
            &*signer,
        )
        .expect("happy path should succeed");
        assert_eq!(receipt.subject_did, subject_did());
        assert_eq!(receipt.signer_did, signer_did());
        assert_eq!(receipt.kind_ref, "route-quality:uptime-30d");
        assert_eq!(receipt.appended_at_unix, 1_700_000_000);
        assert_eq!(receipt.expires_at_unix, Some(1_900_000_000));
        assert_eq!(receipt.overrode_staleness_at_unix, None);
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 1);
        assert_eq!(
            session
                .attestation_log()
                .get(&receipt.attestation_id)
                .expect("unpoisoned")
                .as_ref(),
            Some(&receipt)
        );
    }

    #[test]
    fn attest_a10_session_unknown_kind_rejected() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let err = attest_v2(
            &session,
            subject_did(),
            "not-a-registered-kind",
            None,
            Some([0x42; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect_err("unregistered kind_ref must error");
        match err {
            GovernanceError::UnknownAttestationKind { kind_ref } => {
                assert_eq!(kind_ref, "not-a-registered-kind");
            }
            other => panic!("expected UnknownAttestationKind, got {other:?}"),
        }
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 0);
    }

    #[test]
    fn attest_a11_evidence_xor_evidence_hash_invariant_via_session() {
        // attest_v2 enforces evidence XOR evidence_hash: both
        // supplied must error with InvalidAttestationEvidence.
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let err = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            Some(b"bytes"),
            Some([0x99; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect_err("evidence + evidence_hash XOR must error");
        match err {
            GovernanceError::InvalidArgument { reason } => {
                assert!(
                    reason.contains("exactly one"),
                    "reason must mention XOR invariant: {reason}"
                );
            }
            other => panic!("expected InvalidArgument, got {other:?}"),
        }
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 0);
    }

    #[test]
    fn attest_a12_fixed_clock_deterministic_recorded_at() {
        // Two attest_v2 calls with identical args + same fixed
        // clock must produce identical appended_at_unix + the
        // session ledger holds both (determinism over the
        // session-scoped clock, not SystemTime).
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_777);
        let r1 = attest_v2(
            &session,
            "did:octo:subject-a",
            "route-quality:uptime-30d",
            None,
            Some([0x11; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect("first attest should succeed");
        let r2 = attest_v2(
            &session,
            "did:octo:subject-b",
            "route-quality:uptime-30d",
            None,
            Some([0x22; 32]),
            None,
            None,
            false,
            &*signer,
        )
        .expect("second attest should succeed");
        assert_eq!(r1.appended_at_unix, 1_700_000_777);
        assert_eq!(r2.appended_at_unix, 1_700_000_777);
        assert_eq!(session.attestation_log().len().expect("unpoisoned"), 2);
    }
    /// Every optional field in the canonical envelope is **fixed width**, so
    /// the encoding cannot be made to collide by shifting a boundary.
    ///
    /// This was worth pinning because the encoding looks ambiguous at a
    /// glance: `expires_at_unix` is emitted as either zero or eight bytes
    /// around bare `0x00` delimiters, which reads like the
    /// concatenation-collision shape that `octo-cap-macaroon` §`holder_msg`
    /// explicitly length-prefixes against. It is not, because `snapshot_id`
    /// is `Option<&[u8; 32]>` rather than a variable slice — both optionals
    /// have a width the grammar already fixes, so no two distinct
    /// presence/value combinations can produce the same byte string.
    ///
    /// A collision was attempted here first and came back green, which is the
    /// only reason this note exists. Had it not been built, the "this looks
    /// ambiguous" objection would have been re-derived from the code by
    /// whoever reads it next.
    #[test]
    fn optional_fields_cannot_collide_by_shifting_a_boundary() {
        let (session, signer) = attest_session_with_signer(signer_did(), 1_700_000_000);
        let snapshot = [0x42; 32];

        // The zero snapshot is the discriminating case: if the snapshot
        // field were ever emitted at variable width, an all-zero snapshot
        // would become indistinguishable from an absent one, and the last
        // two rows would collapse into one.
        let zero = [0u8; 32];
        let combos = [
            (None, None),
            (Some(1_u64), None),
            (None, Some(&snapshot)),
            (Some(1_u64), Some(&snapshot)),
            (Some(u64::MAX), Some(&snapshot)),
            (Some(7_u64), None),
            (Some(7_u64), Some(&zero)),
        ];

        let mut ids = Vec::new();
        for (expires, snap) in combos {
            let receipt = attest_v2(
                &session,
                subject_did(),
                "route-quality:uptime-30d",
                None,
                Some([0x42; 32]),
                expires,
                snap,
                false,
                signer.as_ref(),
            )
            .expect("attest");
            ids.push(receipt.attestation_id);
        }

        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            ids.len(),
            "every presence/value combination must produce a distinct attestation id"
        );
    }

    /// Mission `0009-e9`: the receipt's attribution must come off the
    /// signer. `attest_v2` used to take `signer_did` as a parameter and
    /// record it on trust, so a caller could name any DID as the attester
    /// regardless of which key signed. The parameter is gone; this vector
    /// pins that the only remaining source is the signer itself.
    #[test]
    fn attest_a13_receipt_carries_the_signers_own_did() {
        struct DistinctDidSigner;

        impl EnvelopeSigner for DistinctDidSigner {
            fn sign_envelope(&self, _envelope_bytes: &[u8]) -> Result<[u8; 64], String> {
                Ok([0x11; 64])
            }

            fn did(&self) -> String {
                // The canonical DID of a second fixed key — a **different**
                // identity from the fixture signer's, which is the
                // property the vector is about.
                "did:octo:zBKvg9oKQ36gTUb6sHafsV29L2z97HbT5kRcQPJV5t45M".to_string()
            }
        }

        let (session, _) = attest_session_with_signer(signer_did(), 1_700_000_555);
        let receipt = attest_v2(
            &session,
            subject_did(),
            "route-quality:uptime-30d",
            None,
            Some([0x42; 32]),
            Some(1_900_000_000),
            None,
            false,
            &DistinctDidSigner,
        )
        .expect("attest");

        assert_eq!(
            receipt.signer_did, "did:octo:zBKvg9oKQ36gTUb6sHafsV29L2z97HbT5kRcQPJV5t45M",
            "the receipt must carry the signer's own DID; the caller has no \
             other way to influence it"
        );
    }
}
