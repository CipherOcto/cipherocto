//! The revocation record a relayed row carries, and the check a peer makes.
//!
//! # Why the encoding lives here
//!
//! A relayed row's authority is a **signed** piece of data: the revoker signs
//! bytes, and the reader checks the signature over the same bytes. If the two
//! sides computed those bytes differently, the reader would compute a
//! different content address for the same revocation and refuse it — and that
//! failure looks exactly like a forgery.
//!
//! So the canonical encoding has **one home**, and the substrate reaches it
//! the way it reaches everything else: by depending on it. This crate is that
//! home, and it is here rather than in the holder registry or the capability
//! crate for two reasons:
//!
//! - The registry's crate depends on the storage substrate, so a substrate
//!   that depended on the registry would close a dependency cycle.
//! - The capability crate carries the ZK library, and a database has no
//!   business inheriting it to check a signature.
//!
//! The substrate's half of the contract is therefore small and generic: given
//! the bytes a row carries, say whether they are the bytes somebody signed.
//! What a revocation *means* is not this crate's business.
//!
//! # The record's shape
//!
//! The record carries the revoker's **canonical** DID and the revoker's
//! **public key** — not the signature form of the DID (RFC-0873 Rule F2, and
//! RFC-0977's Amendment 2 to RFC-0957-A2 Rule R5). The signature form would
//! carry the key in the DID itself, and RFC-0873 forbids storing it.
//!
//! The record's identity is its **content address**:
//!
//! ```text
//! event_id = BLAKE3(BLAKE3_REVOCATION_EVENT_DOMAIN ‖ canonical_ser(record_unsigned))
//! ```
//!
//! where `record_unsigned` is the record's canonical encoding with the
//! `signature` field **excluded** — not zeroed — and `canonical_ser` is the
//! tree's canonical scheme (RFC-0126 Part 3, `octo_determin::dcs`).
//!
//! The **signature covers the content address**: the digest that is signed is
//! the address, not the bytes. So the address is what a peer verifies, and
//! the record carries no address field to disagree with it.
//!
//! See RFC-0978 §The requirements, R18, and RFC-0977 §Amendment 2.

use octo_determin::dcs::{
    dcs_serialize_bytes, dcs_serialize_string, dcs_serialize_struct, dcs_serialize_u64,
    DCS_MAX_FIELD_ID,
};
use octo_ident::{did_forms::canonical_did_from_key, AlgorithmId, WireDid};

use crate::authorization::Ed25519SignatureBytes;
use crate::error::ProtocolError;

/// The domain separator for the revocation event's content address.
///
/// A domain separator is not decoration: the same bytes under two domains
/// must not produce the same address, or an address from one domain would be
/// accepted in the other. The version suffix is part of the domain, so the
/// encoding can change later without the old addresses meaning anything in
/// the new domain.
pub const BLAKE3_REVOCATION_EVENT_DOMAIN: &[u8] = b"cipherocto:revocation:event:v1";

/// The column a relayed row carries its authority in.
///
/// The substrate looks the column up **by name**, so the row's shape is a
/// protocol rule and not a storage detail. A row without the column carries
/// no authority, and no check is made.
pub const AUTHORITY_COLUMN: &str = "authority";

/// The address of a revocation record's unsigned canonical bytes.
///
/// The address is what the signature covers, and it is the event's identity:
/// the same revocation written twice is one row. See RFC-0977 §Data
/// Structures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentAddress([u8; 32]);

impl ContentAddress {
    /// The address's bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Wrap 32 bytes as an address.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

/// The field ids of the record's canonical struct (RFC-0126 §Struct).
///
/// The ids are part of the encoding: a peer that read the fields in another
/// order would compute another address for the same record, and would refuse
/// it — which looks exactly like a forgery.
const FIELD_CAP_ROOT_HASH: u32 = 1;
const FIELD_REVOKED_BY_DID: u32 = 2;
const FIELD_REVOKER_PUB: u32 = 3;
const FIELD_REVOKED_AT: u32 = 4;
const FIELD_SIGNATURE: u32 = 5;

/// A revocation, as it rides inside a relayed row.
///
/// The shape is RFC-0957-A2's Rule R5 as amended by RFC-0977's Amendment 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevocationRecord {
    /// The capability being revoked — the registry's primary key.
    pub cap_root_hash: [u8; 32],
    /// The revoker's **canonical** DID.
    ///
    /// The canonical DID is the identity; the **public key** is carried beside
    /// it, because the canonical DID is a hash of the key and cannot be
    /// inverted to it. A peer therefore needs no lookup to verify the
    /// signature, and the signature form of the DID is never stored (RFC-0873
    /// Rule F2).
    pub revoked_by_did: WireDid,
    /// The revoker's Ed25519 public key.
    ///
    /// The key the signature is verified under, and the key the canonical DID
    /// is derived from.
    pub revoker_pub: [u8; 32],
    /// When the revocation was made, in unix milliseconds.
    pub revoked_at_millis_unix: u64,
    /// The revoker's signature over the record's **content address**.
    pub signature: Ed25519SignatureBytes,
}

impl RevocationRecord {
    /// The bytes the record's content address is computed over.
    ///
    /// The record's canonical encoding with the `signature` field
    /// **excluded** — not zeroed. Excluding the field is what keeps the
    /// address from being circular: the address names the bytes, and the
    /// bytes cannot contain the address or the signature over it.
    #[must_use]
    pub fn canonical_unsigned_bytes(&self) -> Vec<u8> {
        let cap_root_hash = bytes_field(&self.cap_root_hash);
        let revoked_by_did = string_field(self.revoked_by_did.as_str());
        let revoker_pub = bytes_field(&self.revoker_pub);
        let revoked_at = dcs_serialize_u64(self.revoked_at_millis_unix);

        dcs_serialize_struct(&[
            (FIELD_CAP_ROOT_HASH, &cap_root_hash),
            (FIELD_REVOKED_BY_DID, &revoked_by_did),
            (FIELD_REVOKER_PUB, &revoker_pub),
            (FIELD_REVOKED_AT, &revoked_at),
        ])
        .expect("RFC-0130: the revocation record uses field identifiers 1..=4")
    }

    /// The record's content address: the address of its unsigned bytes.
    ///
    /// This is the event's identity, and it is the digest the revoker signed.
    #[must_use]
    pub fn content_address(&self) -> ContentAddress {
        let mut hasher = blake3::Hasher::new();
        hasher.update(BLAKE3_REVOCATION_EVENT_DOMAIN);
        hasher.update(&self.canonical_unsigned_bytes());
        ContentAddress(*hasher.finalize().as_bytes())
    }

    /// The record's bytes, as a row carries them.
    ///
    /// The full record, the `signature` field included: this is what a
    /// relayed row's `authority` column holds, and what a peer parses.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let cap_root_hash = bytes_field(&self.cap_root_hash);
        let revoked_by_did = string_field(self.revoked_by_did.as_str());
        let revoker_pub = bytes_field(&self.revoker_pub);
        let revoked_at = dcs_serialize_u64(self.revoked_at_millis_unix);
        let signature = bytes_field(&self.signature.0);

        dcs_serialize_struct(&[
            (FIELD_CAP_ROOT_HASH, &cap_root_hash),
            (FIELD_REVOKED_BY_DID, &revoked_by_did),
            (FIELD_REVOKER_PUB, &revoker_pub),
            (FIELD_REVOKED_AT, &revoked_at),
            (FIELD_SIGNATURE, &signature),
        ])
        .expect("RFC-0130: the revocation record uses field identifiers 1..=5")
    }

    /// Parse a record's bytes.
    ///
    /// The parse is schema-driven and strict: a field that is not in the
    /// schema, a field in the wrong order, a field of the wrong length, or
    /// trailing bytes are all refused. A lenient parse would let two
    /// encodings of one record through, and the peer would compute two
    /// addresses for it.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let mut offset = 0usize;

        // Read the field id, and check it is the one the schema expects.
        let next_id = |offset: &mut usize| -> Result<u32, ProtocolError> {
            if *offset + 4 > bytes.len() {
                return Err(ProtocolError::AuthorizationFailed(
                    "the revocation record ends before its fields do".into(),
                ));
            }
            let id = u32::from_be_bytes([
                bytes[*offset],
                bytes[*offset + 1],
                bytes[*offset + 2],
                bytes[*offset + 3],
            ]);
            *offset += 4;
            Ok(id)
        };

        // Read a length-prefixed field's bytes.
        let next_bytes = |offset: &mut usize| -> Result<Vec<u8>, ProtocolError> {
            if *offset + 4 > bytes.len() {
                return Err(ProtocolError::AuthorizationFailed(
                    "the revocation record ends inside a field".into(),
                ));
            }
            let len = u32::from_be_bytes([
                bytes[*offset],
                bytes[*offset + 1],
                bytes[*offset + 2],
                bytes[*offset + 3],
            ]) as usize;
            *offset += 4;
            if len > bytes.len() - *offset {
                return Err(ProtocolError::AuthorizationFailed(
                    "the revocation record's field claims more bytes than the record holds".into(),
                ));
            }
            let value = bytes[*offset..*offset + len].to_vec();
            *offset += len;
            Ok(value)
        };

        let expect_id = |offset: &mut usize, expected: u32| -> Result<(), ProtocolError> {
            let id = next_id(offset)?;
            // RFC-0130 Amendment 2: the range test precedes the schema
            // lookup, so an identifier above the bound is refused as out of
            // range and not as a mismatch with the schema.
            if id > DCS_MAX_FIELD_ID {
                return Err(ProtocolError::FieldIdOutOfRange { id });
            }
            if id != expected {
                return Err(ProtocolError::AuthorizationFailed(format!(
                    "the revocation record's field id is {id}, where {expected} was expected"
                )));
            }
            Ok(())
        };

        expect_id(&mut offset, FIELD_CAP_ROOT_HASH)?;
        let cap_root_hash = fixed_32(&next_bytes(&mut offset)?)?;

        expect_id(&mut offset, FIELD_REVOKED_BY_DID)?;
        let revoked_by_did =
            WireDid::new(String::from_utf8(next_bytes(&mut offset)?).map_err(|_| {
                ProtocolError::AuthorizationFailed(
                    "the revocation record's DID is not valid UTF-8".into(),
                )
            })?);

        expect_id(&mut offset, FIELD_REVOKER_PUB)?;
        let revoker_pub = fixed_32(&next_bytes(&mut offset)?)?;

        // The timestamp is a fixed-width integer: DCS encodes an integer with
        // no length prefix, so this field is read as raw bytes.
        expect_id(&mut offset, FIELD_REVOKED_AT)?;
        if offset + 8 > bytes.len() {
            return Err(ProtocolError::AuthorizationFailed(
                "the revocation record ends inside its timestamp".into(),
            ));
        }
        let revoked_at = fixed_8(&bytes[offset..offset + 8])?;
        offset += 8;

        expect_id(&mut offset, FIELD_SIGNATURE)?;
        let signature = fixed_64(&next_bytes(&mut offset)?)?;

        if offset != bytes.len() {
            return Err(ProtocolError::AuthorizationFailed(
                "the revocation record has bytes after its last field".into(),
            ));
        }

        Ok(Self {
            cap_root_hash,
            revoked_by_did,
            revoker_pub,
            revoked_at_millis_unix: revoked_at,
            signature: Ed25519SignatureBytes(signature),
        })
    }

    /// The check: the revoker's signature verifies over the content address.
    ///
    /// The key is the one the record carries, so no lookup is needed. The
    /// algorithm is not the caller's choice: the record's signature slot is
    /// Ed25519 **by type**.
    pub fn verify(&self, algorithm: &AlgorithmId) -> Result<(), ProtocolError> {
        octo_algo_ed25519::verify_dispatch(
            algorithm,
            &self.revoker_pub,
            self.content_address().as_bytes(),
            &self.signature.0,
        )
        .map_err(|e| ProtocolError::AuthorizationFailed(format!("signature verify: {e}")))
    }

    /// The check under Ed25519, which is what the record's signature slot is.
    pub fn verify_ed25519(&self) -> Result<(), ProtocolError> {
        self.verify(&octo_algo_ed25519::ed25519_algorithm_id())
    }

    /// The full check: the signature verifies, and the DID is the key's.
    ///
    /// The second clause is what makes the attribution mean something: a
    /// record that names a DID its key does not derive would attribute the
    /// revocation to one identity while signing it with another. The check is
    /// made by anyone — the canonical DID is a hash of the key — but it is
    /// made **once**, at the writer (RFC-0957-A2 Rule R8 as amended).
    pub fn check(&self) -> Result<(), ProtocolError> {
        let expected = canonical_did_from_key(&self.revoker_pub);
        if expected.as_str() != self.revoked_by_did.as_str() {
            return Err(ProtocolError::AuthorizationFailed(format!(
                "the revocation names the revoker as {:?}, but its key derives {:?}",
                self.revoked_by_did.as_str(),
                expected.as_str()
            )));
        }
        self.verify_ed25519()
    }
}

/// Encode a byte string as a DCS field value.
///
/// The length bound cannot be exceeded by any field this record holds, so the
/// encoding failure is a broken type definition rather than attacker-
/// controlled input.
fn bytes_field(bytes: &[u8]) -> Vec<u8> {
    dcs_serialize_bytes(bytes).expect("the DCS length bound cannot be exceeded by a fixed field")
}

/// Encode a string as a DCS field value.
fn string_field(value: &str) -> Vec<u8> {
    dcs_serialize_string(value).expect("the DCS length bound cannot be exceeded by a DID")
}

/// Read a fixed 32-byte field.
fn fixed_32(value: &[u8]) -> Result<[u8; 32], ProtocolError> {
    <[u8; 32]>::try_from(value).map_err(|_| {
        ProtocolError::AuthorizationFailed("the revocation record's field is not 32 bytes".into())
    })
}

/// Read a fixed 8-byte field.
fn fixed_8(value: &[u8]) -> Result<u64, ProtocolError> {
    let bytes: [u8; 8] = <[u8; 8]>::try_from(value).map_err(|_| {
        ProtocolError::AuthorizationFailed("the revocation record's field is not 8 bytes".into())
    })?;
    Ok(u64::from_be_bytes(bytes))
}

/// Read a fixed 64-byte field.
fn fixed_64(value: &[u8]) -> Result<[u8; 64], ProtocolError> {
    <[u8; 64]>::try_from(value).map_err(|_| {
        ProtocolError::AuthorizationFailed("the revocation record's field is not 64 bytes".into())
    })
}

/// The bytes of one fixed, signed revocation record.
///
/// This is the **fixture** both trees check: the cipherocto tree asserts that
/// these are the bytes a signed record encodes to, and the substrate asserts
/// that these are the bytes a row's authority holds. If the encoding changes,
/// the fixture stops matching on both sides at once — which is the point. A
/// change to the encoding must be a deliberate act on both sides, not a
/// silent drift.
///
/// The record revokes the capability root `07 07 ... 07`, was made at
/// 1700000000000, and is signed by the key it carries. The key is a test key,
/// published here on purpose: the fixture is only useful if both sides can
/// rebuild it.
pub const REVOCATION_TV_FIXTURE: &[u8] = &[
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x20, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x36,
    0x64, 0x69, 0x64, 0x3a, 0x6f, 0x63, 0x74, 0x6f, 0x3a, 0x7a, 0x42, 0x61, 0x37, 0x75, 0x48, 0x4b,
    0x4b, 0x4d, 0x50, 0x36, 0x64, 0x74, 0x59, 0x78, 0x50, 0x42, 0x4e, 0x42, 0x59, 0x70, 0x50, 0x58,
    0x56, 0x54, 0x47, 0x39, 0x72, 0x52, 0x45, 0x43, 0x36, 0x51, 0x4b, 0x68, 0x31, 0x6a, 0x4d, 0x42,
    0x75, 0x45, 0x33, 0x47, 0x70, 0x58, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x20, 0xed, 0x49,
    0x28, 0xc6, 0x28, 0xd1, 0xc2, 0xc6, 0xea, 0xe9, 0x03, 0x38, 0x90, 0x59, 0x95, 0x61, 0x29, 0x59,
    0x27, 0x3a, 0x5c, 0x63, 0xf9, 0x36, 0x36, 0xc1, 0x46, 0x14, 0xac, 0x87, 0x37, 0xd1, 0x00, 0x00,
    0x00, 0x04, 0x00, 0x00, 0x01, 0x8b, 0xcf, 0xe5, 0x68, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00,
    0x00, 0x40, 0x6a, 0x6d, 0x55, 0x86, 0x26, 0xe2, 0xad, 0x95, 0xac, 0xb7, 0xcb, 0x0e, 0xae, 0x15,
    0x85, 0xbd, 0xf9, 0xfa, 0x9d, 0x66, 0x3f, 0xf1, 0x6b, 0x42, 0x0d, 0x26, 0x7c, 0xdd, 0x8f, 0x7d,
    0x31, 0x34, 0x56, 0xf2, 0x1c, 0xfa, 0x82, 0xd0, 0x43, 0x9c, 0xe0, 0x2a, 0x79, 0x27, 0x26, 0x73,
    0x0c, 0x5a, 0x08, 0x57, 0xfc, 0xa3, 0xdc, 0x2a, 0x52, 0x41, 0x23, 0xd7, 0x32, 0x4f, 0xe8, 0xa2,
    0x2f, 0x00,
];

/// Check the authority a row carries, given the bytes it carries.
///
/// The bytes are the authority record's canonical encoding. The record is
/// parsed and checked **here**, so a substrate needs neither the record's
/// type nor the encoding nor a canonicalizer to make the check — it hands
/// over the bytes and asks.
///
/// This is the whole of the substrate's half of the contract, and it is
/// deliberately small: what a revocation *means* is not the substrate's
/// business.
pub fn verify_authority_bytes(authority: &[u8]) -> Result<(), ProtocolError> {
    let record = RevocationRecord::from_bytes(authority)?;
    record.check()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn sample_record(seed: u8, sign: bool) -> RevocationRecord {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let verifying = signing.verifying_key();
        let mut record = RevocationRecord {
            cap_root_hash: [7u8; 32],
            revoked_by_did: canonical_did_from_key(&verifying.to_bytes()),
            revoker_pub: verifying.to_bytes(),
            revoked_at_millis_unix: 1_700_000_000_000,
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        if sign {
            let address = record.content_address();
            record.signature =
                Ed25519SignatureBytes::from_signature(&signing.sign(address.as_bytes()));
        }
        record
    }

    #[test]
    fn the_unsigned_bytes_exclude_the_signature() {
        let signed = sample_record(3, true);
        let unsigned = sample_record(3, false);

        // The signature is the only difference, and the unsigned bytes do not
        // carry it.
        assert_eq!(
            signed.canonical_unsigned_bytes(),
            unsigned.canonical_unsigned_bytes()
        );
        assert_ne!(signed.signature, unsigned.signature);
        assert!(!signed
            .canonical_unsigned_bytes()
            .windows(64)
            .any(|w| w == &signed.signature.0[..]));
    }

    #[test]
    fn the_address_is_the_address_of_the_unsigned_bytes() {
        let record = sample_record(3, true);
        let mut hasher = blake3::Hasher::new();
        hasher.update(BLAKE3_REVOCATION_EVENT_DOMAIN);
        hasher.update(&record.canonical_unsigned_bytes());
        assert_eq!(
            record.content_address(),
            ContentAddress(*hasher.finalize().as_bytes())
        );
        // And it is not the address of the record's own bytes.
        let mut other = blake3::Hasher::new();
        other.update(BLAKE3_REVOCATION_EVENT_DOMAIN);
        other.update(&record.to_bytes());
        assert_ne!(
            record.content_address(),
            ContentAddress(*other.finalize().as_bytes())
        );
    }

    #[test]
    fn the_address_is_domain_separated() {
        // The same bytes under another domain must not produce the same
        // address, or an address from one domain would pass in the other.
        let bytes = b"the same bytes";
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"another domain");
        hasher.update(bytes);
        let other = ContentAddress(*hasher.finalize().as_bytes());
        assert_ne!(content_address_of(bytes), other);
    }

    fn content_address_of(bytes: &[u8]) -> ContentAddress {
        let mut hasher = blake3::Hasher::new();
        hasher.update(BLAKE3_REVOCATION_EVENT_DOMAIN);
        hasher.update(bytes);
        ContentAddress(*hasher.finalize().as_bytes())
    }

    #[test]
    fn a_signed_record_verifies() {
        let record = sample_record(3, true);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        record
            .verify(&algorithm)
            .expect("a signed record must verify");
        record
            .check()
            .expect("a signed record must pass the full check");
    }

    #[test]
    fn the_record_round_trips_through_its_bytes() {
        let record = sample_record(3, true);
        let bytes = record.to_bytes();
        let parsed = RevocationRecord::from_bytes(&bytes).expect("the record must parse");
        assert_eq!(parsed, record);
    }

    #[test]
    fn the_bytes_level_check_takes_the_authority_bytes() {
        let record = sample_record(3, true);
        let bytes = record.to_bytes();
        verify_authority_bytes(&bytes).expect("a signed record must pass the bytes-level check");

        // A blob that is not a record is refused, not accepted.
        assert!(verify_authority_bytes(b"not a record").is_err());
    }

    #[test]
    fn an_unsigned_record_does_not_verify() {
        let record = sample_record(3, false);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        assert!(record.verify(&algorithm).is_err());
    }

    #[test]
    fn a_tampered_record_does_not_verify() {
        let mut record = sample_record(3, true);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        record
            .verify(&algorithm)
            .expect("the untampered record verifies");

        record.cap_root_hash = [8u8; 32];
        assert!(
            record.verify(&algorithm).is_err(),
            "a changed capability must not verify against the old signature"
        );
    }

    #[test]
    fn a_record_that_names_another_identity_is_refused() {
        // The DID is the identity: a record whose DID is not the one its key
        // derives would attribute the revocation to one identity while
        // signing it with another.
        let mut record = sample_record(3, true);
        let other = SigningKey::from_bytes(&[9u8; 32]);
        record.revoked_by_did = canonical_did_from_key(&other.verifying_key().to_bytes());
        let err = record.check().expect_err("the mismatch must be refused");
        assert!(err.to_string().contains("derives"), "got: {err}");
    }

    #[test]
    fn a_field_identifier_above_the_dcs_bound_is_refused_as_out_of_range() {
        // RFC-0130 Amendment 2: an identifier above the bound is refused as
        // out of range and not as a mismatch with the schema, so the two
        // refusals are distinguishable by their value.
        let mut bytes = sample_record(3, true).to_bytes();
        bytes[0..4].copy_from_slice(&(DCS_MAX_FIELD_ID + 1).to_be_bytes());
        let err = RevocationRecord::from_bytes(&bytes).expect_err("the record must be refused");
        assert!(
            matches!(err, ProtocolError::FieldIdOutOfRange { id } if id == DCS_MAX_FIELD_ID + 1),
            "got: {err}"
        );
    }

    #[test]
    fn a_field_identifier_that_does_not_match_is_refused_as_a_mismatch() {
        // The other refusal, and it must stay a different value: a mismatch
        // says the record's field order or shape is wrong, an out-of-range
        // identifier says the record names a field the corpus forbids.
        let mut bytes = sample_record(3, true).to_bytes();
        bytes[0..4].copy_from_slice(&9u32.to_be_bytes());
        let err = RevocationRecord::from_bytes(&bytes).expect_err("the record must be refused");
        assert!(
            matches!(err, ProtocolError::AuthorizationFailed(_)),
            "got: {err}"
        );
    }

    #[test]
    fn the_fixture_is_the_bytes_a_signed_record_encodes_to() {
        // The fixture is rebuilt from its inputs, so a change to the encoding
        // shows up here as a change to these bytes — and the committed fixture
        // stops matching.
        let record = sample_record(3, true);
        assert_eq!(record.to_bytes(), REVOCATION_TV_FIXTURE);
    }

    #[test]
    fn the_fixture_passes_the_check() {
        verify_authority_bytes(REVOCATION_TV_FIXTURE)
            .expect("the fixture is a signed record, so it must pass the check");
    }
}
