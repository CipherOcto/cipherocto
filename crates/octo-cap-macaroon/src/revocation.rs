//! The revocation event — the row a revocation is written as.
//!
//! # Why the revocation is a row and not a field
//!
//! A revocation used to be a column on the holder record
//! (`revoked_at_millis_unix`), and that column was **updated** when the
//! capability was revoked. Two things were wrong with that, and both were
//! found by the propagation review:
//!
//! - A row that is updated is a row that can be **replayed**. A stale holder
//!   row that arrives after a revocation would clear it, and a capability that
//!   revives is worse than one that was never revoked.
//! - A column that changes is a column the row channel has to carry as an
//!   update. The channel carries rows.
//!
//! So the revocation is a **row of its own**, in the registry's own file, and
//! the holder row is never updated and never deleted (RFC-0977 §Data
//! Structures).
//!
//! # The event's identity
//!
//! The row's primary key is the **content address** of the revocation
//! record's unsigned canonical bytes. Two properties follow, and both are
//! wanted:
//!
//! - The same revocation written twice is **one row**. The second write
//!   collides with the first and is a no-op.
//! - The row is a pure function of the record. Two nodes that receive the
//!   same revocation agree on its key without talking to each other.
//!
//! See RFC-0977 §Data Structures and §Algorithms, and RFC-0957-A2's Rules
//! R5, R6 and R11.

use octo_ident::WireDid;
use octo_protocol::authorization::Ed25519SignatureBytes;
use octo_protocol::revocation::RevocationRecord;

/// The content address of a revocation record's unsigned canonical bytes.
///
/// It lives with the record it addresses, and with the domain constant the
/// address is taken over — one module, one fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RevocationEventId([u8; 32]);

impl RevocationEventId {
    /// The event's identity: the address of the record's unsigned bytes.
    #[must_use]
    pub fn from_record(record: &RevocationRecord) -> Self {
        Self(*record.content_address().as_bytes())
    }

    /// The address's bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Wrap 32 bytes as an event id.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

/// What a peer knows about a revocation event's **attribution**.
///
/// Two facts live in a revocation event, and the tree keeps them apart:
///
/// - **The revocation.** It is present or absent and it never leaves
///   (RFC-0977 Rule L1). Its presence is the read predicate: a capability is
///   revoked **iff** an event row exists for it (Rule F6).
/// - **The attribution.** It says **who** revoked. A peer may hold the row
///   and still not be able to name the revoker, because the row's signature
///   does not verify.
///
/// So a failure to verify never un-revokes the capability, and it never
/// invents a revoker either. The row is reported as **unattributed**
/// (RFC-0977 Rule F5), and the revocation stands.
///
/// See [`RevocationEvent::attribution`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RevocationAttribution {
    /// The record verifies: the revoker is named by the record, and the
    /// record's DID is the one its key derives.
    Attributed(RevocationRecord),
    /// The record does not verify. The revocation stands; the attribution is
    /// withheld, and the reason says why.
    Unattributed {
        /// Why the row could not be attributed.
        reason: String,
    },
}

impl RevocationAttribution {
    /// The record, when the row could be attributed.
    #[must_use]
    pub fn record(&self) -> Option<&RevocationRecord> {
        match self {
            Self::Attributed(record) => Some(record),
            Self::Unattributed { .. } => None,
        }
    }

    /// Whether the row could be attributed.
    #[must_use]
    pub fn is_attributed(&self) -> bool {
        matches!(self, Self::Attributed(_))
    }
}

/// The row a revocation is written as.
///
/// The row carries the record's fields and the record's identity. It is a
/// **view** of the record, not a second copy of it: [`RevocationEvent::to_record`]
/// rebuilds the record, and the rebuilt record's content address is the row's
/// primary key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevocationEvent {
    /// The content address — the row's primary key.
    pub event_id: RevocationEventId,
    /// The capability being revoked.
    pub cap_root_hash: [u8; 32],
    /// The revoker's **canonical** DID.
    pub revoked_by_did: String,
    /// The revoker's public key — the signature is verified against it.
    pub revoker_pub: Vec<u8>,
    /// When the revocation was made, in unix milliseconds.
    ///
    /// **Informational.** The timestamp is the revoker's wall clock, and it
    /// orders nothing: it must not be used to order two revocations, to say
    /// which of two records is newer, or to expire anything. The writer's LSN
    /// orders rows (RFC-0977 §Determinism Requirements).
    pub revoked_at_millis_unix: u64,
    /// The revoker's signature over the content address.
    pub signature: Vec<u8>,
}

impl RevocationEvent {
    /// The row for a signed record.
    #[must_use]
    pub fn from_record(record: &RevocationRecord) -> Self {
        Self {
            event_id: RevocationEventId::from_record(record),
            cap_root_hash: record.cap_root_hash,
            revoked_by_did: record.revoked_by_did.as_str().to_owned(),
            revoker_pub: record.revoker_pub.to_vec(),
            revoked_at_millis_unix: record.revoked_at_millis_unix,
            signature: record.signature.0.to_vec(),
        }
    }

    /// Rebuild the record the row carries.
    ///
    /// # Errors
    /// Returns `None` when the row's key or signature is not the width the
    /// record's types require. A row that cannot be read back into a record
    /// is a row the peer cannot check, so it is refused rather than
    /// half-read.
    #[must_use]
    pub fn to_record(&self) -> Option<RevocationRecord> {
        let revoker_pub: [u8; 32] = self.revoker_pub.clone().try_into().ok()?;
        let signature: [u8; 64] = self.signature.clone().try_into().ok()?;
        Some(RevocationRecord {
            cap_root_hash: self.cap_root_hash,
            revoked_by_did: WireDid::new(self.revoked_by_did.clone()),
            revoker_pub,
            revoked_at_millis_unix: self.revoked_at_millis_unix,
            signature: Ed25519SignatureBytes(signature),
        })
    }

    /// Whether the row's identity is the address of the record it carries.
    ///
    /// The check is not vacuous: the address is **derived** from the record's
    /// unsigned bytes, and the row's primary key is a separate field. A row
    /// whose key is not the address of its record is a row that says one thing
    /// in its key and another in its body.
    #[must_use]
    pub fn address_matches(&self) -> bool {
        self.to_record()
            .map(|record| RevocationEventId::from_record(&record) == self.event_id)
            .unwrap_or(false)
    }

    /// What a peer knows about this row's attribution.
    ///
    /// The row is **checked, not trusted**: the record is rebuilt from the
    /// row, the row's key is checked against the record's content address, and
    /// the record's signature and its DID binding are verified. A row that
    /// fails any of those is **unattributed** — the revocation still stands
    /// (the row exists, so the capability is revoked), and the revoker is not
    /// named.
    ///
    /// This is the peer half of Rule F5, and it is why the check is here and
    /// not only at the writer: a writer's check says the row the writer wrote
    /// was authorized; this says whether the row **this peer holds** can be
    /// attributed.
    #[must_use]
    pub fn attribution(&self) -> RevocationAttribution {
        let Some(record) = self.to_record() else {
            return RevocationAttribution::Unattributed {
                reason: "the row cannot be read back into a record".to_owned(),
            };
        };
        if !self.address_matches() {
            return RevocationAttribution::Unattributed {
                reason: "the row's key is not the content address of the record it carries"
                    .to_owned(),
            };
        }
        match record.check() {
            Ok(()) => RevocationAttribution::Attributed(record),
            Err(e) => RevocationAttribution::Unattributed {
                reason: e.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use octo_ident::did_forms::canonical_did_from_key;

    fn signed_record(seed: u8) -> RevocationRecord {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let verifying = signing.verifying_key();
        let mut record = RevocationRecord {
            cap_root_hash: [7u8; 32],
            revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
            revoker_pub: verifying.to_bytes(),
            revoked_at_millis_unix: 1_700_000_000_000,
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        let address = record.content_address();
        record.signature = Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));
        record
    }

    #[test]
    fn the_row_round_trips_through_the_record() {
        let record = signed_record(3);
        let event = RevocationEvent::from_record(&record);
        assert_eq!(event.to_record(), Some(record.clone()));
    }

    #[test]
    fn the_event_id_is_the_address_of_the_record() {
        let record = signed_record(3);
        let event = RevocationEvent::from_record(&record);
        assert_eq!(event.event_id, RevocationEventId::from_record(&record));
        assert!(event.address_matches());
    }

    #[test]
    fn a_row_whose_key_is_another_record_s_address_does_not_match() {
        let record = signed_record(3);
        let mut event = RevocationEvent::from_record(&record);
        event.event_id = RevocationEventId::from_record(&signed_record(9));
        assert!(!event.address_matches());
    }

    #[test]
    fn a_row_whose_key_is_wrong_width_cannot_be_read_back() {
        let record = signed_record(3);
        let mut event = RevocationEvent::from_record(&record);
        event.revoker_pub = vec![0u8; 31];
        assert!(event.to_record().is_none());
        assert!(!event.address_matches());
    }
}
