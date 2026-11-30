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
//! See RFC-0978 §The requirements, R18.

use borsh::{BorshDeserialize, BorshSerialize};
use octo_ident::{AlgorithmId, WireDid};

use crate::authorization::{verify_authorization_signature, Ed25519SignatureBytes};
use crate::error::ProtocolError;

/// The domain separator for the registry's content address.
///
/// A domain separator is not decoration: the same bytes under two domains
/// must not produce the same address, or an address from one domain would be
/// accepted in the other. The version suffix is part of the domain, so the
/// encoding can change later without the old addresses meaning anything in
/// the new domain.
pub const CONTENT_ADDRESS_DOMAIN: &[u8] = b"cipherocto:registry:content-address:v1";

/// The column a relayed row carries its authority in.
///
/// The substrate looks the column up **by name**, so the row's shape is a
/// protocol rule and not a storage detail. A row without the column carries
/// no authority, and no check is made.
pub const AUTHORITY_COLUMN: &str = "authority";

/// The address of a row's signed bytes, in the registry's domain.
///
/// The address is what the signature covers, and it is what a reader
/// compares against the bytes it is about to install. See RFC-0978 §Data
/// Structures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct ContentAddress([u8; 32]);

impl ContentAddress {
    /// The address's bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Wrap 32 bytes as an address.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

/// The content address of `signed_bytes`, in the registry's domain.
///
/// The function is pinned here rather than left to each side, because an
/// address is only meaningful if both sides compute it the same way.
pub fn content_address(signed_bytes: &[u8]) -> ContentAddress {
    let mut hasher = blake3::Hasher::new();
    hasher.update(CONTENT_ADDRESS_DOMAIN);
    hasher.update(signed_bytes);
    ContentAddress(*hasher.finalize().as_bytes())
}

/// A revocation, as it rides inside a relayed row.
///
/// The shape is the one RFC-0957-A2 states. The **canonical bytes** are this
/// record's encoding with the signature slot zeroed — the same convention the
/// rest of the tree's signed payloads hold, so one signing convention covers
/// the substrate.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct RevocationRecord {
    /// The capability being revoked — the registry's primary key.
    pub cap_root_hash: [u8; 32],
    /// The revoker's **signature form** DID: it carries the key, so a peer
    /// can check the signature without a lookup.
    pub revoked_by_did: WireDid,
    /// When the revocation was made, in unix milliseconds.
    pub revoked_at_millis_unix: u64,
    /// The record's content address: the address of its signed bytes.
    ///
    /// The address is **derived** from the signed bytes, and the signed bytes
    /// carry this slot zeroed. That is what keeps the pair from being
    /// circular: the address names the bytes, and the bytes cannot contain
    /// the address.
    ///
    /// A reader recomputes the address and compares it with this one. The
    /// check is not vacuous, because the carried address is not covered by
    /// the signature — it is covered by being *derived* from the bytes the
    /// signature does cover.
    pub content_address: ContentAddress,
    /// The revoker's signature over the canonical bytes of the record with
    /// the signature slot zeroed.
    pub signature: Ed25519SignatureBytes,
}

impl RevocationRecord {
    /// The bytes the revoker signed.
    ///
    /// The record's canonical encoding with the signature slot zeroed, so a
    /// signed record and an unsigned one differ only in that one field. The
    /// encoding of a fixed-shape record cannot fail — an encoding failure
    /// here is a broken type definition, not attacker-controlled input — so
    /// it panics rather than returning an empty preimage. An empty preimage
    /// would make the signature a constant and turn the encoding failure into
    /// a forgery vector.
    pub fn canonical_signed_bytes(&self) -> Vec<u8> {
        let mut zeroed = self.clone();
        // Both derived slots are zeroed: the signature is what the bytes are
        // signed over, and the address is what the bytes are addressed by.
        zeroed.signature = Ed25519SignatureBytes([0u8; 64]);
        zeroed.content_address = ContentAddress([0u8; 32]);
        borsh::to_vec(&zeroed).expect("borsh encoding of a fixed-shape revocation is infallible")
    }

    /// The record's content address: the address of its canonical bytes.
    pub fn content_address(&self) -> ContentAddress {
        content_address(&self.canonical_signed_bytes())
    }

    /// The check: the revoker's signature verifies over the canonical bytes.
    ///
    /// The signature-form DID carries the verifying key, so no lookup is
    /// needed. An unregistered algorithm fails closed.
    pub fn verify(&self, algorithm: &AlgorithmId) -> Result<(), ProtocolError> {
        verify_authorization_signature(
            algorithm,
            &self.revoked_by_did,
            &self.canonical_signed_bytes(),
            &self.signature,
        )
    }

    /// The check under Ed25519, which is what the record's signature slot
    /// is.
    ///
    /// The record's signature is Ed25519 **by type** — the slot is
    /// [`Ed25519SignatureBytes`] — so the algorithm is not the caller's
    /// choice here. A caller with a different algorithm in mind is verifying
    /// a different record.
    pub fn verify_ed25519(&self) -> Result<(), ProtocolError> {
        self.verify(&octo_algo_ed25519::ed25519_algorithm_id())
    }

    /// The full check: the signature verifies over the canonical bytes, and
    /// the carried address matches those bytes.
    ///
    /// Both clauses are checked, and neither is vacuous.
    pub fn check(&self) -> Result<(), ProtocolError> {
        let expected = self.content_address();
        if expected != self.content_address {
            return Err(ProtocolError::AuthorizationFailed(format!(
                "the revocation's content address ({:?}) does not match the address of its \
                 signed bytes ({:?})",
                self.content_address.as_bytes(),
                expected.as_bytes()
            )));
        }
        self.verify_ed25519()
    }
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
/// 1700000000000, and is signed by the DID its own bytes carry. The key is a
/// test key, published here on purpose: the fixture is only useful if both
/// sides can rebuild it.
pub const REVOCATION_TV_FIXTURE: &[u8] = &[
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    0x36, 0x00, 0x00, 0x00, 0x64, 0x69, 0x64, 0x3a, 0x6f, 0x63, 0x74, 0x6f, 0x3a, 0x7a, 0x47, 0x79,
    0x47, 0x4b, 0x78, 0x4d, 0x79, 0x67, 0x31, 0x70, 0x39, 0x53, 0x73, 0x48, 0x66, 0x6d, 0x31, 0x35,
    0x4d, 0x6b, 0x4e, 0x55, 0x75, 0x31, 0x75, 0x39, 0x54, 0x4e, 0x32, 0x4a, 0x74, 0x54, 0x73, 0x70,
    0x63, 0x64, 0x6d, 0x72, 0x74, 0x47, 0x55, 0x64, 0x73, 0x65, 0x00, 0x68, 0xe5, 0xcf, 0x8b, 0x01,
    0x00, 0x00, 0xff, 0x94, 0x4a, 0xf1, 0x89, 0xc9, 0xb4, 0x5d, 0xf0, 0xc4, 0xbd, 0xca, 0x82, 0x4f,
    0x46, 0x00, 0x2f, 0x83, 0x65, 0x00, 0x4c, 0x2b, 0x47, 0x9d, 0x0d, 0x9c, 0x0b, 0x83, 0x21, 0x96,
    0xb9, 0x5f, 0xf4, 0xb8, 0x6c, 0x12, 0x86, 0xc6, 0x8c, 0x9d, 0xfd, 0x49, 0xb6, 0xd4, 0x89, 0x0c,
    0x46, 0xac, 0x7d, 0xa7, 0x26, 0xc9, 0xd6, 0x06, 0x17, 0x84, 0x77, 0x82, 0x4f, 0xd3, 0x86, 0x0d,
    0x94, 0xe8, 0x5c, 0x6b, 0x98, 0xf1, 0xd7, 0xda, 0x06, 0x77, 0xa7, 0x9e, 0xfd, 0xd6, 0x5f, 0xd7,
    0xe6, 0x31, 0x9b, 0xe0, 0xaa, 0x28, 0x45, 0xab, 0xde, 0x84, 0xf6, 0x55, 0x74, 0x40, 0xab, 0xe7,
    0x03, 0x0e,
];

/// Check the authority a row carries, given the bytes it carries.
///
/// The bytes are the authority record's canonical encoding. The record is
/// parsed and checked **here**, so a substrate needs neither the record's
/// type nor the encoding nor a borsh dependency to make the check — it
/// hands over the bytes and asks.
///
/// This is the whole of the substrate's half of the contract, and it is
/// deliberately small: what a revocation *means* is not the substrate's
/// business.
pub fn verify_authority_bytes(authority: &[u8]) -> Result<(), ProtocolError> {
    let record: RevocationRecord = borsh::from_slice(authority).map_err(|e| {
        ProtocolError::AuthorizationFailed(format!(
            "the row's authority is not a revocation record: {e}"
        ))
    })?;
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
            revoked_by_did: WireDid::new(format!(
                "did:octo:z{}",
                bs58::encode(verifying.to_bytes()).into_string()
            )),
            revoked_at_millis_unix: 1_700_000_000_000,
            content_address: ContentAddress([0u8; 32]),
            signature: Ed25519SignatureBytes([0u8; 64]),
        };
        if sign {
            let bytes = record.canonical_signed_bytes();
            record.signature = Ed25519SignatureBytes::from_signature(&signing.sign(&bytes));
            record.content_address = content_address(&bytes);
        }
        record
    }

    #[test]
    fn the_signed_bytes_are_the_record_with_the_signature_zeroed() {
        let signed = sample_record(3, true);
        let unsigned = sample_record(3, false);

        // The signature is the only difference.
        assert_eq!(
            signed.canonical_signed_bytes(),
            unsigned.canonical_signed_bytes()
        );
        assert_ne!(signed.signature, unsigned.signature);
    }

    #[test]
    fn the_address_is_the_address_of_the_canonical_bytes() {
        let record = sample_record(3, true);
        assert_eq!(
            record.content_address(),
            content_address(&record.canonical_signed_bytes())
        );
        // And it is not the address of the signed record's own bytes.
        assert_ne!(
            record.content_address(),
            content_address(&borsh::to_vec(&record).unwrap())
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
        assert_ne!(content_address(bytes), other);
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
    fn the_carried_address_must_match_the_signed_bytes() {
        // The carried address is not covered by the signature — it is
        // covered by being derived from the bytes the signature does cover.
        // A changed address is caught by the check, not by the signature.
        let mut record = sample_record(3, true);
        record.content_address = ContentAddress([1u8; 32]);
        let err = record
            .check()
            .expect_err("a changed address must be refused");
        assert!(err.to_string().contains("content address"), "got: {err}");
    }

    #[test]
    fn the_bytes_level_check_takes_the_authority_bytes() {
        let record = sample_record(3, true);
        let bytes = borsh::to_vec(&record).unwrap();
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
    fn the_fixture_is_the_bytes_a_signed_record_encodes_to() {
        // The fixture is rebuilt from its inputs, so a change to the encoding
        // shows up here as a change to these bytes — and the committed fixture
        // stops matching.
        let record = sample_record(3, true);
        assert_eq!(borsh::to_vec(&record).unwrap(), REVOCATION_TV_FIXTURE);
    }

    #[test]
    fn the_fixture_passes_the_check() {
        verify_authority_bytes(REVOCATION_TV_FIXTURE)
            .expect("the fixture is a signed record, so it must pass the check");
    }

    #[test]
    fn the_signature_form_did_carries_the_key() {
        // The DID is the key: a record whose DID names a different key does
        // not verify, and no lookup is involved.
        let mut record = sample_record(3, true);
        let algorithm = octo_algo_ed25519::ed25519_algorithm_id();
        let other = SigningKey::from_bytes(&[9u8; 32]);
        record.revoked_by_did = WireDid::new(format!(
            "did:octo:z{}",
            bs58::encode(other.verifying_key().to_bytes()).into_string()
        ));
        assert!(record.verify(&algorithm).is_err());
    }
}
