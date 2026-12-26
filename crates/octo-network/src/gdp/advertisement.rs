//! Gateway Advertisement (RFC-0851 §4, extended by RFC-0854p-b §4)

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::gdp::error::GdpError;
use crate::gdp::overlay_endpoint::OverlayEndpoint;

/// Current accepted advertisement version (RFC-0854p-b §4).
pub const GATEWAY_ADVERTISEMENT_VERSION_V2: u16 = 0x0002;

/// Domain-separation label for `vk_roots_root` leaves (RFC-0854p-b §4).
pub const VK_ADVERT_LEAF_DOMAIN: &[u8] = b"cipherocto/vk/advert/leaf/v1";

/// Gateway Advertisement (GADV)
///
/// Advertises gateway capabilities, transport endpoints, and routes.
/// All Merkle roots use BLAKE3-256.
///
/// Version `0x0002` adds `vk_roots_root` (field 11) and moves
/// `overlay_endpoints` to field 12 and `signature` to field 13. A version-1
/// advertisement is not accepted after the RFC-0854p-b acceptance edit.
#[derive(Debug, Clone)]
pub struct GatewayAdvertisement {
    /// Protocol version (`0x0002`)
    pub version: u16,
    /// Gateway identifier (32 bytes)
    pub gateway_id: [u8; 32],
    /// Network identifier
    pub network_id: u32,
    /// Strictly monotonic sequence per gateway
    pub sequence: u64,
    /// Logical timestamp
    pub logical_timestamp: u64,
    /// Gateway class (enum value)
    pub gateway_class: u16,
    /// Merkle root of capabilities
    pub capabilities_root: [u8; 32],
    /// Merkle root of transport endpoints
    pub transport_root: [u8; 32],
    /// Merkle root of route vectors
    pub route_root: [u8; 32],
    /// Trust score commitment (RFC-0860)
    pub trust_root: [u8; 32],
    /// Commitment to the gateway's accepted manifest-root set, scoped to
    /// `network_id` (RFC-0854p-b §4)
    pub vk_roots_root: [u8; 32],
    /// Overlay endpoints
    pub overlay_endpoints: Vec<OverlayEndpoint>,
    /// Ed25519 signature (64 bytes)
    pub signature: [u8; 64],
}

impl GatewayAdvertisement {
    /// Compute the Merkle root of a set of items using BLAKE3-256.
    ///
    /// Delegates to the shared `common::merkle` module for RFC 6962 consistency.
    pub fn compute_merkle_root(items: &[[u8; 32]]) -> [u8; 32] {
        crate::common::merkle::compute_merkle_root(items)
    }

    /// Compute signing bytes for signature verification: the canonical DCS
    /// encoding of fields 1–12 (field id + value, in declaration order),
    /// excluding `signature` (field 13).
    ///
    /// Field 12 (`overlay_endpoints`) is a `DVEC<OverlayEndpoint>` whose
    /// endpoints are ordered strictly ascending by
    /// `(transport_type, endpoint_hash, priority, bandwidth_class, flags)`.
    /// An `OverlayEndpoint` is the DCS struct of its five declared fields 1–5.
    pub fn to_signing_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_field(&mut bytes, 1, &self.version.to_be_bytes());
        write_field(&mut bytes, 2, &self.gateway_id);
        write_field(&mut bytes, 3, &self.network_id.to_be_bytes());
        write_field(&mut bytes, 4, &self.sequence.to_be_bytes());
        write_field(&mut bytes, 5, &self.logical_timestamp.to_be_bytes());
        write_field(&mut bytes, 6, &self.gateway_class.to_be_bytes());
        write_field(&mut bytes, 7, &self.capabilities_root);
        write_field(&mut bytes, 8, &self.transport_root);
        write_field(&mut bytes, 9, &self.route_root);
        write_field(&mut bytes, 10, &self.trust_root);
        write_field(&mut bytes, 11, &self.vk_roots_root);

        let mut endpoints = self.overlay_endpoints.clone();
        endpoints.sort_by_key(endpoint_key);
        let mut encoded_endpoints = Vec::new();
        encoded_endpoints.extend_from_slice(&(endpoints.len() as u32).to_be_bytes());
        for endpoint in &endpoints {
            write_field(
                &mut encoded_endpoints,
                1,
                &endpoint.transport_type.to_be_bytes(),
            );
            write_field(&mut encoded_endpoints, 2, &endpoint.endpoint_hash);
            write_field(&mut encoded_endpoints, 3, &endpoint.priority.to_be_bytes());
            write_field(
                &mut encoded_endpoints,
                4,
                &endpoint.bandwidth_class.to_be_bytes(),
            );
            write_field(&mut encoded_endpoints, 5, &endpoint.flags.to_be_bytes());
        }
        write_field(&mut bytes, 12, &encoded_endpoints);
        bytes
    }

    /// Validate version `0x0002` and the strictly ascending five-field endpoint
    /// order (RFC-0854p-b §4).
    ///
    /// A version-1 advertisement, or an endpoint list with an adjacent pair
    /// not strictly ascending (including two equal in all five fields), is
    /// refused as an invalid advertisement.
    pub fn validate_v2(&self) -> Result<(), GdpError> {
        if self.version != GATEWAY_ADVERTISEMENT_VERSION_V2 {
            return Err(GdpError::InvalidAdvertisement {
                reason: format!("advertisement version {:#06x} is not 0x0002", self.version),
            });
        }
        for pair in self.overlay_endpoints.windows(2) {
            if endpoint_key(&pair[0]) >= endpoint_key(&pair[1]) {
                return Err(GdpError::InvalidAdvertisement {
                    reason: "overlay_endpoints are not strictly ascending in the five-field order"
                        .into(),
                });
            }
        }
        Ok(())
    }

    /// Sign the advertisement in place over the fields-1–12 preimage.
    /// Endpoints are placed in canonical five-field order before signing.
    /// Class B.
    pub fn sign_with_seed(&mut self, seed: &[u8; 32]) -> Result<(), GdpError> {
        self.overlay_endpoints.sort_by_key(endpoint_key);
        self.validate_v2()?;
        let signing_key = SigningKey::from_bytes(seed);
        self.signature = signing_key.sign(&self.to_signing_bytes()).to_bytes();
        Ok(())
    }

    /// Verify the gateway signature over the received fields-1–12 bytes.
    ///
    /// The advertisement must be version 2 with its endpoints already in
    /// strictly ascending canonical order; the verifier does not sort or
    /// re-encode a non-canonical list.
    pub fn verify_signature(&self, public_key: &[u8; 32]) -> Result<(), GdpError> {
        self.validate_v2()?;
        let verifying_key =
            VerifyingKey::from_bytes(public_key).map_err(|_| GdpError::InvalidSignature)?;
        let signature = Signature::from_bytes(&self.signature);
        verifying_key
            .verify_strict(&self.to_signing_bytes(), &signature)
            .map_err(|_| GdpError::InvalidSignature)
    }
}

fn endpoint_key(endpoint: &OverlayEndpoint) -> (u16, [u8; 32], u16, u16, u64) {
    (
        endpoint.transport_type,
        endpoint.endpoint_hash,
        endpoint.priority,
        endpoint.bandwidth_class,
        endpoint.flags,
    )
}

fn write_field(out: &mut Vec<u8>, field_id: u32, payload: &[u8]) {
    out.extend_from_slice(&field_id.to_be_bytes());
    out.extend_from_slice(payload);
}

/// Compute `vk_roots_root` over `(mission_id, vk_root)` pairs for one
/// advertisement's `network_id` (RFC-0854p-b §4).
///
/// Pairs are sorted ascending by `mission_id` (lexicographic bytes); the
/// caller supplies at most one pair per `mission_id`. The tree is
/// domain-separated and non-duplicating:
///
/// ```text
/// leaf_hash(mission_id, vk_root) =
///     BLAKE3(0x00 || "cipherocto/vk/advert/leaf/v1" || mission_id || vk_root)
/// internal(left, right) = BLAKE3(0x01 || left || right)
/// For n > 1, split at k = largest power of two strictly less than n.
/// An odd trailing leaf is its own subtree and is never duplicated.
/// An empty set yields [0x00; 32].
/// ```
pub fn compute_vk_roots_root(entries: &[([u8; 32], [u8; 32])]) -> [u8; 32] {
    if entries.is_empty() {
        return [0u8; 32];
    }
    let mut sorted: Vec<([u8; 32], [u8; 32])> = entries.to_vec();
    sorted.sort_by_key(|pair| pair.0);
    let leaves: Vec<[u8; 32]> = sorted
        .iter()
        .map(|(mission_id, vk_root)| advert_leaf_hash(mission_id, vk_root))
        .collect();
    advert_mth(&leaves)
}

fn advert_mth(leaves: &[[u8; 32]]) -> [u8; 32] {
    if leaves.len() == 1 {
        return leaves[0];
    }
    let k = leaves.len().next_power_of_two() / 2;
    let left = advert_mth(&leaves[..k]);
    let right = advert_mth(&leaves[k..]);
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x01]);
    hasher.update(&left);
    hasher.update(&right);
    *hasher.finalize().as_bytes()
}

fn advert_leaf_hash(mission_id: &[u8; 32], vk_root: &[u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&[0x00]);
    hasher.update(VK_ADVERT_LEAF_DOMAIN);
    hasher.update(mission_id);
    hasher.update(vk_root);
    *hasher.finalize().as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_string(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn sample_advertisement() -> GatewayAdvertisement {
        GatewayAdvertisement {
            version: GATEWAY_ADVERTISEMENT_VERSION_V2,
            gateway_id: [0x01; 32],
            network_id: 1,
            sequence: 2,
            logical_timestamp: 1000,
            gateway_class: 0x0001,
            capabilities_root: [0x0A; 32],
            transport_root: [0x0B; 32],
            route_root: [0x0C; 32],
            trust_root: [0x0D; 32],
            vk_roots_root: [0x0E; 32],
            overlay_endpoints: vec![],
            signature: [0u8; 64],
        }
    }

    #[test]
    fn test_merkle_root_empty() {
        let root = GatewayAdvertisement::compute_merkle_root(&[]);
        assert_eq!(root, [0u8; 32]);
    }

    #[test]
    fn test_merkle_root_single() {
        let items = [[1u8; 32]];
        let root = GatewayAdvertisement::compute_merkle_root(&items);
        assert_ne!(root, [0u8; 32]);
    }

    #[test]
    fn test_merkle_root_deterministic() {
        let items = [[1u8; 32], [2u8; 32], [3u8; 32]];
        let r1 = GatewayAdvertisement::compute_merkle_root(&items);
        let r2 = GatewayAdvertisement::compute_merkle_root(&items);
        assert_eq!(r1, r2);
    }

    #[test]
    fn test_merkle_root_different_order() {
        let items_a = [[1u8; 32], [2u8; 32]];
        let items_b = [[2u8; 32], [1u8; 32]];
        let r1 = GatewayAdvertisement::compute_merkle_root(&items_a);
        let r2 = GatewayAdvertisement::compute_merkle_root(&items_b);
        assert_ne!(r1, r2);
    }

    #[test]
    fn test_merkle_root_odd_count() {
        let items = [[1u8; 32], [2u8; 32], [3u8; 32]];
        let root = GatewayAdvertisement::compute_merkle_root(&items);
        // Should not panic and produce valid root
        assert_ne!(root, [0u8; 32]);
    }

    #[test]
    fn test_signing_bytes_deterministic() {
        let adv = sample_advertisement();
        let b1 = adv.to_signing_bytes();
        let b2 = adv.to_signing_bytes();
        assert_eq!(b1, b2);
    }

    #[test]
    fn test_signing_bytes_excludes_signature() {
        let mut adv = sample_advertisement();
        let b1 = adv.to_signing_bytes();
        adv.signature = [0xFFu8; 64];
        let b2 = adv.to_signing_bytes();
        assert_eq!(b1, b2);
    }

    #[test]
    fn test_signing_bytes_cover_vk_roots_root_and_endpoints() {
        let mut adv = sample_advertisement();
        let base = adv.to_signing_bytes();
        adv.vk_roots_root[0] ^= 0xFF;
        assert_ne!(base, adv.to_signing_bytes());

        let mut adv = sample_advertisement();
        adv.overlay_endpoints = vec![OverlayEndpoint {
            transport_type: 0x0001,
            endpoint_hash: [0x11; 32],
            priority: 2,
            bandwidth_class: 3,
            flags: 1,
        }];
        let base = adv.to_signing_bytes();
        adv.overlay_endpoints[0].priority = 9;
        assert_ne!(base, adv.to_signing_bytes());
        // The field id is present (DCS encoding, not raw values).
        assert_eq!(&base[0..4], &1u32.to_be_bytes());
        assert_eq!(&base[4..6], &2u16.to_be_bytes());
    }

    #[test]
    fn gateway_advertisement_v2_vector() {
        let mut adv = GatewayAdvertisement {
            version: 0x0002,
            gateway_id: [0x01; 32],
            network_id: 1,
            sequence: 2,
            logical_timestamp: 1000,
            gateway_class: 0x0001,
            capabilities_root: [0x0A; 32],
            transport_root: [0x0B; 32],
            route_root: [0x0C; 32],
            trust_root: [0x0D; 32],
            vk_roots_root: [0x0E; 32],
            overlay_endpoints: vec![
                OverlayEndpoint {
                    transport_type: 0x0002,
                    endpoint_hash: [0x22; 32],
                    priority: 1,
                    bandwidth_class: 5,
                    flags: 4,
                },
                OverlayEndpoint {
                    transport_type: 0x0001,
                    endpoint_hash: [0x11; 32],
                    priority: 2,
                    bandwidth_class: 3,
                    flags: 1,
                },
            ],
            signature: [0u8; 64],
        };
        let preimage = adv.to_signing_bytes();
        assert_eq!(preimage.len(), 400);
        assert_eq!(
            hex_string(blake3::hash(&preimage).as_bytes()),
            "55e1cd86296f8ecc9b2bfd060a2d18d94193773a75686ef685ec4d9cf818899b"
        );
        // Canonical endpoint order: transport_type 1 then 2.
        let expected_preimage_hex = "00000001000200000002010101010101010101010101010101010101010101010101010101010101010100000003000000010000000400000000000000020000000500000000000003e8000000060001000000070a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a000000080b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b000000090c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0000000a0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0000000b0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0000000c00000002000000010001000000021111111111111111111111111111111111111111111111111111111111111111000000030002000000040003000000050000000000000001000000010002000000022222222222222222222222222222222222222222222222222222222222222222000000030001000000040005000000050000000000000004";
        assert_eq!(hex_string(&preimage), expected_preimage_hex);

        // Signing sorts the received endpoint list into canonical order.
        adv.sign_with_seed(&[0x33; 32]).unwrap();
        assert_eq!(
            hex_string(
                &SigningKey::from_bytes(&[0x33; 32])
                    .verifying_key()
                    .to_bytes()
            ),
            "17cb79fb2b4120f2b1ec65e4198d6e08b28e813feb01e4a400839b85e18080ce"
        );
        assert_eq!(
            hex_string(&adv.signature),
            "a25709a2ba5b2cb3755b4d3e1a3fb4e2d2d278b30fdb6bfc67c91d1542b6190c0b4dd95ff7f2b2f7c2ba628b9c94fb360edacb3ed00bff9e4898ce345e17120c"
        );
        let public = SigningKey::from_bytes(&[0x33; 32])
            .verifying_key()
            .to_bytes();
        // Signing placed the endpoints in canonical order, so verification
        // succeeds as-is; a reordered list is refused before verification.
        adv.verify_signature(&public).unwrap();
        let mut unsorted = adv.clone();
        unsorted.overlay_endpoints.reverse();
        assert!(matches!(
            unsorted.verify_signature(&public),
            Err(GdpError::InvalidAdvertisement { .. })
        ));
    }

    #[test]
    fn v2_refusals() {
        // Version 1 is not accepted after the acceptance edit.
        let mut adv = sample_advertisement();
        adv.version = 1;
        assert!(matches!(
            adv.validate_v2(),
            Err(GdpError::InvalidAdvertisement { .. })
        ));

        // Non-ascending endpoints are refused.
        let mut adv = sample_advertisement();
        adv.overlay_endpoints = vec![
            OverlayEndpoint {
                transport_type: 0x0002,
                endpoint_hash: [0x22; 32],
                priority: 1,
                bandwidth_class: 5,
                flags: 4,
            },
            OverlayEndpoint {
                transport_type: 0x0001,
                endpoint_hash: [0x11; 32],
                priority: 2,
                bandwidth_class: 3,
                flags: 1,
            },
        ];
        assert!(matches!(
            adv.validate_v2(),
            Err(GdpError::InvalidAdvertisement { .. })
        ));

        // Equal in all five fields is not strictly ascending.
        let endpoint = OverlayEndpoint {
            transport_type: 0x0001,
            endpoint_hash: [0x11; 32],
            priority: 1,
            bandwidth_class: 1,
            flags: 1,
        };
        let mut adv = sample_advertisement();
        adv.overlay_endpoints = vec![endpoint.clone(), endpoint.clone()];
        assert!(matches!(
            adv.validate_v2(),
            Err(GdpError::InvalidAdvertisement { .. })
        ));

        // Tie on the first two fields resolves on priority; descending priority
        // is refused, ascending accepted.
        let make = |priority| OverlayEndpoint {
            transport_type: 0x0001,
            endpoint_hash: [0x11; 32],
            priority,
            bandwidth_class: 1,
            flags: 1,
        };
        let mut descending = sample_advertisement();
        descending.overlay_endpoints = vec![make(2), make(1)];
        assert!(descending.validate_v2().is_err());
        let mut ascending = sample_advertisement();
        ascending.overlay_endpoints = vec![make(1), make(2)];
        assert!(ascending.validate_v2().is_ok());
    }

    #[test]
    fn vk_roots_root_vectors() {
        assert_eq!(compute_vk_roots_root(&[]), [0u8; 32]);
        let l1 = advert_leaf_hash(&[0x11; 32], &[0xAA; 32]);
        let l2 = advert_leaf_hash(&[0x22; 32], &[0xBB; 32]);
        assert_eq!(
            hex_string(&l1),
            "c5c45698352fa32721e6b3bf20d719b179487263fe9be16d808657f26506d5d7"
        );
        assert_eq!(
            hex_string(&l2),
            "7ac8c2f0959418487f5bd5b6770ef2e3b6343089ef49776603a420b99c1eda01"
        );
        let two = compute_vk_roots_root(&[([0x22; 32], [0xBB; 32]), ([0x11; 32], [0xAA; 32])]);
        assert_eq!(
            hex_string(&two),
            "bac4374268f2a6c5041248ac056e41c6bf7c48a1409a59ec5adac44457d42b35"
        );

        let l3 = advert_leaf_hash(&[0x33; 32], &[0xCC; 32]);
        assert_eq!(
            hex_string(&l3),
            "1449c82e6c275f7311544046133ee434ba2bcb5e8683a04422556ad309faf4ea"
        );
        let three = compute_vk_roots_root(&[
            ([0x11; 32], [0xAA; 32]),
            ([0x22; 32], [0xBB; 32]),
            ([0x33; 32], [0xCC; 32]),
        ]);
        assert_eq!(
            hex_string(&three),
            "f781e7737bffdb9e8fcf458e90ab102740dfc6c3367406f75efe74d43eb19d2e"
        );
    }
}
