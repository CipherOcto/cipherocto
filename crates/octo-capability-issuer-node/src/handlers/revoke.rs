//! `CAPABILITY_REVOKE` handler (RFC-0871 §Roles and Authorities, mission
//! 0871d-capability-issuer-node).
//!
//! Receives: `<cap_root_hash: [u8; 32]>` — the registry primary key of the
//! capability to revoke.
//! Returns: `<cap_root_hash: [u8; 32], revoked: bool>`.
//!
//! ## Why the request carries a 32-byte key
//!
//! It used to carry `token_id: MacaroonId`, a 16-byte identifier. `HolderRegistry`
//! is keyed by `cap_root_hash: [u8; 32]` and its `revoke` takes that key, so a
//! 16-byte identifier **cannot address the registry at all** — there is no
//! lookup-by-channel-id anywhere in the workspace to bridge them. The stub
//! returned `acknowledged: true` for a `token_id` it had no way to resolve, so
//! the lie was invisible until the identifier was checked against the key it
//! had to name.
//!
//! A holder holding its own macaroon computes the key with
//! `compute_cap_root_hash_from_wire`, so the 32-byte form is derivable by the
//! party that legitimately wants to revoke.
//!
//! RFC-0871 §Roles and Authorities does not specify this payload kind's wire
//! form; the 16-byte identifier was an implementation choice from mission
//! 0871d. Nothing consumes it in production, so nothing breaks.
//!
//! ## Production semantics
//!
//! `HolderRegistry::revoke` is idempotent (revoked stays revoked; there is no
//! un-revoke). `revoked` in the response means **this registry holds a record
//! for this key and has marked it revoked** — not "a request was received".
//!
//! `revoked: false` means this registry has no record for that key. That is a
//! definite answer, not an unknown, so it is a response rather than an error:
//! the caller learns the capability was never registered here. Eventual-
//! consistency gossip for revocation propagation across nodes is a separate
//! concern (RFC-0957-A1 revocation sync — not yet spec'd).
//!
//! ## The authorization for the revoke is now **carried by the request**
//!
//! The request carries a **signed revocation record**, and the registry's
//! authority check is a **precondition of the write** (RFC-0957-A2 Rule R8,
//! RFC-0977 Amendment 2). A revoke whose revoker is not authorized writes no
//! row and leaves the capability active.
//!
//! This closes the boundary this handler used to document. The old request
//! carried only the capability's key, so **any caller that reached this
//! payload kind could revoke any capability this node knew**. The envelope's
//! own signature and TTL are checked upstream in the dispatcher, but nothing
//! tied the signer to the capability being revoked.
//!
//! Two RFCs said so, and the tree said it differently from them:
//!
//! - RFC-0957-A1 §Roles and Authorities gives the **Token Issuer** the
//!   authority "mint + revoke + register". That is a role statement, not a
//!   request rule: it says the issuer may revoke, not how a request proves
//!   the sender is the issuer.
//! - **No RFC allocated a caveat for a delegation**, so a delegate's revoke
//!   had no shape to arrive in. RFC-0957-A2 §3.3 allocates the caveat; the
//!   registry holds no delegation registry, so the delegated branch is
//!   refused rather than accepted (see the registry's authority check).
//!
//! The **holder's** branch is the one that works: the holder signs the
//! record's content address with its own key, the record carries the
//! holder's canonical DID, and the registry compares the two through
//! `identity_dids_equal_checked` (RFC-0873 Rule F4).

use borsh::{BorshDeserialize, BorshSerialize};
use octo_cap_macaroon::HolderRegistry;
use octo_protocol::revocation::RevocationRecord;
use octo_protocol::ProtocolError;

use super::HandlerOutput;

/// Request payload for `CAPABILITY_REVOKE`.
///
/// Wire form: borsh — the signed revocation record's fields.
///
/// The request **is** the record. The capability's key alone cannot be
/// revoked: a revoke that carries no authority is a revoke any caller may
/// invoke (RFC-0957-A2 Rule R8).
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RevokeRequest {
    /// 32-byte registry primary key (`cap_root_hash`). The holder computes it
    /// from its own macaroon via `compute_cap_root_hash_from_wire`.
    pub cap_root_hash: [u8; 32],
    /// The revoker's **canonical** DID.
    pub revoked_by_did: String,
    /// The revoker's Ed25519 public key — the signature is verified under it.
    pub revoker_pub: [u8; 32],
    /// When the revocation was made, in unix milliseconds.
    pub revoked_at_millis_unix: u64,
    /// The revoker's signature over the record's content address.
    pub signature: [u8; 64],
}

impl RevokeRequest {
    /// The record the request carries.
    ///
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if the record cannot be
    /// assembled.
    pub fn to_record(&self) -> Result<RevocationRecord, ProtocolError> {
        Ok(RevocationRecord {
            cap_root_hash: self.cap_root_hash,
            revoked_by_did: octo_ident::WireDid::new(self.revoked_by_did.clone()),
            revoker_pub: self.revoker_pub,
            revoked_at_millis_unix: self.revoked_at_millis_unix,
            signature: octo_protocol::authorization::Ed25519SignatureBytes(self.signature),
        })
    }
}

impl RevokeRequest {
    /// Decode from borsh wire form.
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if borsh decode fails.
    pub fn from_borsh(bytes: &[u8]) -> Result<Self, ProtocolError> {
        borsh::from_slice(bytes).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
    }

    /// Encode to borsh wire form.
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if borsh encode fails.
    pub fn to_borsh(&self) -> Result<Vec<u8>, ProtocolError> {
        borsh::to_vec(self).map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))
    }
}

/// Response payload for `CAPABILITY_REVOKE`.
///
/// Wire form: borsh (`cap_root_hash`, `revoked`).
#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, PartialEq, Eq)]
pub struct RevokeResponse {
    /// 32-byte registry primary key (echoed back).
    pub cap_root_hash: [u8; 32],
    /// True only if this registry holds a record for `cap_root_hash` and has
    /// marked it revoked. False when the registry has no such record.
    pub revoked: bool,
}

/// `CAPABILITY_REVOKE` handler.
///
/// Holds the node's registry. It holds **no clock**: the revocation's
/// timestamp is the **revoker's** wall clock, it rides in the record, and it
/// is informational — the writer's LSN orders rows (RFC-0977 §Determinism
/// Requirements). A writer that read a clock would put one in the write
/// path.
pub struct RevokeHandler<'a> {
    registry: &'a dyn HolderRegistry,
}

impl<'a> RevokeHandler<'a> {
    /// Construct a `RevokeHandler` bound to a registry.
    #[must_use]
    pub const fn new(registry: &'a dyn HolderRegistry) -> Self {
        Self { registry }
    }

    /// Revoke the capability named by `req` in this node's registry.
    ///
    /// # Errors
    /// Returns `ProtocolError::AuthorizationFailed` if the registry read or
    /// write fails, or if the response cannot be serialized. A capability the
    /// registry does not know is **not** an error — the response says
    /// `revoked: false`.
    pub fn handle(&self, req: &RevokeRequest) -> Result<HandlerOutput, ProtocolError> {
        let known = self
            .registry
            .lookup(&req.cap_root_hash)
            .map_err(|e| ProtocolError::AuthorizationFailed(format!("registry lookup: {e}")))?
            .is_some();

        let mut revoked = false;
        if known {
            // The registry checks the record and the revoker's authority, and
            // writes the revocation **event row**. A failure writes no row
            // and leaves the capability active.
            let record = req.to_record().map_err(|e| {
                ProtocolError::AuthorizationFailed(format!("revocation record: {e}"))
            })?;
            self.registry
                .revoke(&record)
                .map_err(|e| ProtocolError::AuthorizationFailed(format!("registry revoke: {e}")))?;
            revoked = true;
        }

        let response = RevokeResponse {
            cap_root_hash: req.cap_root_hash,
            revoked,
        };
        let payload = borsh::to_vec(&response)
            .map_err(|e| ProtocolError::AuthorizationFailed(e.to_string()))?;
        let note = if revoked {
            format!("revoked {:02x?}", req.cap_root_hash)
        } else {
            format!(
                "not revoked: this registry holds no record for {:02x?}",
                req.cap_root_hash
            )
        };
        Ok(HandlerOutput::response(
            payload,
            octo_protocol::payload_kind::CAPABILITY_REVOKE_RESPONSE,
        )
        .with_note(note))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use octo_cap_macaroon::holder_record::{CapabilityClass, CapabilityTokenLike, HolderRecord};
    use octo_cap_macaroon::HolderKind;
    use octo_ident::did_forms::canonical_did_from_key;
    use octo_protocol::authorization::Ed25519SignatureBytes;
    use octo_time::wall::FixedClock;
    use octo_wallet::ed25519_dalek::{Signer, SigningKey};

    fn sample_registry() -> Arc<dyn HolderRegistry> {
        Arc::new(octo_ident_storage::StoolapHolderRegistry::open_in_memory().unwrap())
    }

    /// The holder's key pair, fixed by the seed.
    fn holder_key(seed: u8) -> [u8; 32] {
        SigningKey::from_bytes(&[seed; 32])
            .verifying_key()
            .to_bytes()
    }

    /// Register a capability whose holder is the party the seed fixes.
    ///
    /// The holder's DID is the **canonical** DID of its key: that is the
    /// shape the registry's authority check compares against.
    fn register(reg: &dyn HolderRegistry, cap_root_hash: [u8; 32], seed: u8) -> HolderRecord {
        let pub_key = holder_key(seed);
        let did = canonical_did_from_key(&pub_key);
        let record = HolderRecord::from_capability(
            &CapabilityTokenLike {
                cap_root_hash,
                class: CapabilityClass::V1,
            },
            &pub_key,
            did.as_str(),
            None,
            0,
        );
        reg.insert(record.clone()).expect("insert");
        record
    }

    /// A signed revocation request, made by the party the seed fixes.
    fn signed_request(cap_root_hash: [u8; 32], seed: u8) -> RevokeRequest {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let pub_key = signing.verifying_key().to_bytes();
        let mut record = RevocationRecord {
            cap_root_hash,
            revoked_by_did: canonical_did_from_key(&pub_key),
            revoker_pub: pub_key,
            revoked_at_millis_unix: 1_700_000_500_000,
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        let address = record.content_address();
        record.signature = Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));
        RevokeRequest {
            cap_root_hash: record.cap_root_hash,
            revoked_by_did: record.revoked_by_did.as_str().to_owned(),
            revoker_pub: record.revoker_pub,
            revoked_at_millis_unix: record.revoked_at_millis_unix,
            signature: record.signature.0,
        }
    }

    fn response_from(out: &HandlerOutput) -> RevokeResponse {
        let payload = out
            .response_payload
            .as_ref()
            .expect("response payload present");
        borsh::from_slice(payload).expect("decode RevokeResponse")
    }

    #[test]
    fn revoke_request_borsh_round_trip() {
        let req = signed_request([0xab; 32], 0x77);
        let bytes = req.to_borsh().unwrap();
        let back = RevokeRequest::from_borsh(&bytes).unwrap();
        assert_eq!(back, req);
    }

    /// Revoking a registered capability writes a **revocation event row**,
    /// which is the whole point. The holder row is not touched: it carries no
    /// revocation state, and it is never updated.
    #[test]
    fn revoking_a_registered_capability_writes_a_revocation_event_row() {
        let reg = sample_registry();
        let cap_root_hash = [0x42; 32];
        register(&*reg, cap_root_hash, 0x77);

        let out = RevokeHandler::new(&*reg)
            .handle(&signed_request(cap_root_hash, 0x77))
            .expect("revoke");

        assert!(
            response_from(&out).revoked,
            "a known capability must report revoked"
        );
        assert!(
            reg.is_revoked(&cap_root_hash).expect("is_revoked"),
            "the registry must hold the revocation event row"
        );

        // The holder row is still there, and it is **unchanged**: the
        // revocation is a row of its own.
        let after = reg
            .lookup(&cap_root_hash)
            .expect("lookup")
            .expect("still present");
        assert_eq!(after.cap_root_hash, cap_root_hash);
    }

    /// A revoked capability is no longer active. This is the property that
    /// makes revocation a security control rather than a bookkeeping entry —
    /// `verify_with_resolve` consults `lookup_active`.
    #[test]
    fn a_revoked_capability_is_no_longer_active() {
        let reg = sample_registry();
        let clock = FixedClock::new(1_700_000_500_000);
        let cap_root_hash = [0x43; 32];
        register(&*reg, cap_root_hash, 0x77);
        assert!(
            reg.lookup_active(&cap_root_hash, &clock)
                .expect("active")
                .record
                .is_some(),
            "a freshly registered capability is active"
        );

        RevokeHandler::new(&*reg)
            .handle(&signed_request(cap_root_hash, 0x77))
            .expect("revoke");

        assert!(
            reg.lookup_active(&cap_root_hash, &clock)
                .expect("active")
                .record
                .is_none(),
            "a revoked capability must not resolve as active"
        );
    }

    /// The anti-lie test. The stub answered `true` to every request, including
    /// ones naming a capability it had never heard of.
    #[test]
    fn revoking_an_unknown_capability_reports_not_revoked() {
        let reg = sample_registry();
        let out = RevokeHandler::new(&*reg)
            .handle(&signed_request([0xde; 32], 0x77))
            .expect("unknown revoke is an answer, not an error");
        assert!(
            !response_from(&out).revoked,
            "a capability this registry never registered cannot have been revoked"
        );
    }

    /// **The authority check.** A revoke signed by somebody who is not the
    /// holder is refused, and nothing is written. The old handler let any
    /// caller revoke any capability this node knew.
    #[test]
    fn a_revoke_by_a_stranger_is_refused() {
        let reg = sample_registry();
        let cap_root_hash = [0x46; 32];
        register(&*reg, cap_root_hash, 0x77);

        let err = RevokeHandler::new(&*reg)
            .handle(&signed_request(cap_root_hash, 0x99))
            .expect_err("a stranger's revoke must be refused");
        assert!(
            err.to_string().contains("not authorized"),
            "the refusal must name the authority, got: {err}"
        );
        assert!(
            !reg.is_revoked(&cap_root_hash).expect("is_revoked"),
            "a refused revoke must leave the capability active"
        );
    }

    /// Idempotence is the registry's documented contract; the handler must not
    /// turn a repeat revoke into a failure or a different answer.
    #[test]
    fn revoking_twice_still_reports_revoked() {
        let reg = sample_registry();
        let cap_root_hash = [0x44; 32];
        register(&*reg, cap_root_hash, 0x77);
        let handler = RevokeHandler::new(&*reg);
        let req = signed_request(cap_root_hash, 0x77);
        assert!(response_from(&handler.handle(&req).unwrap()).revoked);
        assert!(
            response_from(&handler.handle(&req).unwrap()).revoked,
            "revoke is idempotent, so the second call still reports revoked"
        );
    }

    /// Revocation is recorded under the holder's `HolderKind`, so a record of
    /// another kind sharing the key is not silently revoked.
    #[test]
    fn revocation_preserves_the_record_kind_and_holder() {
        let reg = sample_registry();
        let cap_root_hash = [0x45; 32];
        let record = register(&*reg, cap_root_hash, 0x77);
        RevokeHandler::new(&*reg)
            .handle(&signed_request(cap_root_hash, 0x77))
            .expect("revoke");
        let after = reg.lookup(&cap_root_hash).unwrap().unwrap();
        assert_eq!(after.kind, HolderKind::V1);
        assert_eq!(after.holder_pub, record.holder_pub);
        assert_eq!(after.holder_did, record.holder_did);
    }

    #[test]
    fn revoke_response_borsh_round_trip() {
        let resp = RevokeResponse {
            cap_root_hash: [0xef; 32],
            revoked: true,
        };
        let bytes = borsh::to_vec(&resp).unwrap();
        let back: RevokeResponse = borsh::from_slice(&bytes).unwrap();
        assert_eq!(back, resp);
    }
}
