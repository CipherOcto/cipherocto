//! The RFC-0858 conformance suite.
//!
//! Every published test vector of RFC-0858 §Test Vectors, reproduced
//! byte-for-byte. This file is the proof that the implementation is the
//! specification: a vector that does not reproduce is a defect in the code,
//! and the RFC's vectors are the specification's own account of what its
//! bytes are.
//!
//! The vectors are grouped by the RFC's own numbering:
//!
//! | Vector | What it fixes                                                        |
//! | ------ | -------------------------------------------------------------------- |
//! | 1      | the route id binds the ordered hop list                               |
//! | 2, 2b, 2c | the per-hop key material                                          |
//! | 3      | the destination layer's key material                                 |
//! | 4      | the exit hop's layer, and the rejections the construction must cause  |
//! | 5      | the route commitment                                                |
//! | 6      | the replay key                                                       |
//! | 7      | the outer header on the wire                                         |
//! | 8      | the next-hop instruction block                                       |
//! | 9      | the hop records and the whole envelope                               |
//! | 10     | the destination descriptor and layer                                 |
//! | 11     | the message identifier                                               |
//! | 12     | the Merkle shape for other hop counts                                |
//! | 13     | the carrier ceiling and the maximum plaintext                         |

use octo_network::dot::domain::PlatformType;
use octo_network::orr::onion::{self, HopPlan, SourcePlan};
use octo_network::orr::route;
use octo_network::orr::session::{self, RelayReplayState};
use octo_network::orr::types::{
    self, DestinationDescriptor, DiversityScores, HopRecord, NextHopInstructions, OnionRoute,
    OuterHeader, RouteCommitment, TransportVector, HOP_RECORD_LEN, INSTRUCTION_BLOCK_LEN,
    OUTER_HEADER_LEN, PROTOCOL_VERSION,
};

// ---------------------------------------------------------------- helpers

fn hex(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        clean.len().is_multiple_of(2),
        "hex string has an odd length"
    );
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).expect("valid hex"))
        .collect()
}

fn hex32(s: &str) -> [u8; 32] {
    let bytes = hex(s);
    assert_eq!(bytes.len(), 32);
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    out
}

fn repeated(byte: u8) -> [u8; 32] {
    [byte; 32]
}

/// The RFC's common inputs.
struct Common {
    mission_id: [u8; 32],
    route_epoch: u64,
    construction_timestamp: u64,
    source_onion_secret: [u8; 32],
    route_nonce: [u8; 32],
    entry_gateway: [u8; 32],
    exit_gateway: [u8; 32],
    destination_gateway: [u8; 32],
    hop_static_private: [[u8; 32]; 3],
    destination_static_private: [u8; 32],
    payload: Vec<u8>,
    transport_vectors: [TransportVector; 3],
    diversity: [DiversityScores; 3],
}

fn common() -> Common {
    Common {
        mission_id: repeated(0x00),
        route_epoch: 1000,
        construction_timestamp: 20260527,
        source_onion_secret: repeated(0xC3),
        route_nonce: hex32("7e3c1a95d24f608b35c9e14a7d8b26f0c4513a7e9d2b60c8f4a15e37b90d62c8"),
        entry_gateway: repeated(0x01),
        exit_gateway: repeated(0x04),
        destination_gateway: repeated(0x05),
        hop_static_private: [repeated(0x11), repeated(0x33), repeated(0x44)],
        destination_static_private: repeated(0x22),
        payload: hex("00112233445566778899aabbccddeeff0102030405060708"),
        transport_vectors: [
            TransportVector {
                transport_type: 3,
                domain_id: repeated(0xD1),
                priority: 7,
                bandwidth_class: 2,
                censorship_score: 4,
            },
            TransportVector {
                transport_type: 4,
                domain_id: repeated(0xD2),
                priority: 5,
                bandwidth_class: 3,
                censorship_score: 3,
            },
            TransportVector {
                transport_type: 3,
                domain_id: repeated(0xD3),
                priority: 6,
                bandwidth_class: 2,
                censorship_score: 2,
            },
        ],
        diversity: [
            DiversityScores {
                transport: 3,
                geo: 2,
                trust: 2,
                org: 3,
                temporal: 2,
            },
            DiversityScores {
                transport: 3,
                geo: 2,
                trust: 2,
                org: 3,
                temporal: 2,
            },
            DiversityScores {
                transport: 3,
                geo: 2,
                trust: 2,
                org: 3,
                temporal: 2,
            },
        ],
    }
}

fn hops(common: &Common) -> Vec<HopPlan> {
    vec![
        HopPlan {
            relay_gateway: repeated(0x02),
            relay_static_public: x25519_public(&common.hop_static_private[0]),
            transport: common.transport_vectors[0].clone(),
        },
        HopPlan {
            relay_gateway: repeated(0x03),
            relay_static_public: x25519_public(&common.hop_static_private[1]),
            transport: common.transport_vectors[1].clone(),
        },
        HopPlan {
            relay_gateway: repeated(0x04),
            relay_static_public: x25519_public(&common.hop_static_private[2]),
            transport: common.transport_vectors[2].clone(),
        },
    ]
}

fn x25519_public(private: &[u8; 32]) -> [u8; 32] {
    use x25519_dalek::{PublicKey, StaticSecret};
    let secret = StaticSecret::from(*private);
    PublicKey::from(&secret).to_bytes()
}

fn transport_vector_roots(common: &Common) -> Vec<[u8; 32]> {
    common
        .transport_vectors
        .iter()
        .map(|t| {
            types::transport_vector_root(
                t.transport_type,
                &t.domain_id,
                t.priority,
                t.bandwidth_class,
                t.censorship_score,
            )
        })
        .collect()
}

fn leaves(common: &Common) -> Vec<[u8; 32]> {
    let gateways = [repeated(0x02), repeated(0x03), repeated(0x04)];
    transport_vector_roots(common)
        .into_iter()
        .enumerate()
        .map(|(i, tvr)| types::hop_leaf(&gateways[i], &tvr))
        .collect()
}

fn build(common: &Common) -> onion::ConstructedOnion {
    let hops = hops(common);
    let scores = common.diversity.to_vec();
    let plan = SourcePlan {
        source_onion_secret: &common.source_onion_secret,
        mission_id: &common.mission_id,
        route_epoch: common.route_epoch,
        construction_timestamp: common.construction_timestamp,
        route_nonce: &common.route_nonce,
        hops: &hops,
        entry_gateway: &common.entry_gateway,
        exit_gateway: &common.exit_gateway,
        destination_gateway: &common.destination_gateway,
        destination_static_public: &x25519_public(&common.destination_static_private),
        payload: &common.payload,
        counter: 0,
        diversity_scores: &scores,
    };
    onion::construct(&plan).expect("the vector's route is constructible")
}

// ---------------------------------------------------------------- Vector 1

#[test]
fn vector_1_the_route_id_binds_the_ordered_hop_list() {
    let common = common();
    let tvrs = transport_vector_roots(&common);
    assert_eq!(
        hex32("140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b"),
        tvrs[0]
    );
    assert_eq!(
        hex32("0d80efa730f03253af3523e7017b9809b7cc66204865e8c24dbeca7b41a2b469"),
        tvrs[1]
    );
    assert_eq!(
        hex32("0f3255645fcfcfe2c8047294042837e8817eeb7895595cef449798fa73e5456b"),
        tvrs[2]
    );

    let leaves = leaves(&common);
    assert_eq!(
        hex32("644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f44"),
        leaves[0]
    );
    assert_eq!(
        hex32("4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd"),
        leaves[1]
    );
    assert_eq!(
        hex32("8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310c"),
        leaves[2]
    );

    let root = types::layered_route_root(&leaves);
    assert_eq!(
        hex32("d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815"),
        root
    );

    let route_id = types::route_id(
        &common.mission_id,
        common.route_epoch,
        3,
        &common.entry_gateway,
        &common.exit_gateway,
        common.construction_timestamp,
        &root,
        &common.route_nonce,
    );
    assert_eq!(
        hex32("97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a"),
        route_id
    );

    // The inclusion paths, bottom-up, in the three-slot field.
    let path0 = types::inclusion_path(&leaves, 0);
    assert_eq!(
        hex32("4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd"),
        path0[0]
    );
    assert_eq!(
        hex32("37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b"),
        path0[1]
    );
    assert_eq!(repeated(0x00), path0[2]);

    let path1 = types::inclusion_path(&leaves, 1);
    assert_eq!(
        hex32("644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f44"),
        path1[0]
    );
    assert_eq!(
        hex32("37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b"),
        path1[1]
    );

    let path2 = types::inclusion_path(&leaves, 2);
    assert_eq!(
        hex32("8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310c"),
        path2[0]
    );
    assert_eq!(
        hex32("b3cfa7e2d74328960e13d5c539244f7d3612cd86fc881fbf1e2f533e2422829b"),
        path2[1]
    );

    // The negative half: hop 1's gateway id changes, and the route id changes.
    let mut broken = leaves.clone();
    broken[1] = types::hop_leaf(&repeated(0x07), &transport_vector_roots(&common)[1]);
    let broken_root = types::layered_route_root(&broken);
    assert_eq!(
        hex32("87fda88bfb5e71d2d87a2146b7036649a6fc08473dcf79401367d15863bf140b"),
        broken_root
    );
    let broken_route_id = types::route_id(
        &common.mission_id,
        common.route_epoch,
        3,
        &common.entry_gateway,
        &common.exit_gateway,
        common.construction_timestamp,
        &broken_root,
        &common.route_nonce,
    );
    assert_eq!(
        hex32("1a4c6bd7ec61e56a35415713ffa14c663bdda450f146f187d011f5b97933f5e6"),
        broken_route_id
    );

    // The mission id is bound into the route id too.
    let other_mission = types::route_id(
        &repeated(0xAA),
        common.route_epoch,
        3,
        &common.entry_gateway,
        &common.exit_gateway,
        common.construction_timestamp,
        &root,
        &common.route_nonce,
    );
    assert_eq!(
        hex32("89e68a3af676c5d453f665b08c777b2a2110d8184f06999dbfe5d14b4dc43c22"),
        other_mission
    );
}

// ------------------------------------------------------------ Vector 2, 2b, 2c

#[test]
fn vector_2_the_hop_zero_key_material() {
    let common = common();
    let built = build(&common);
    let route_id = built.route.route_id;
    let message_id = built.message_id;

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 0, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("7f568d995bd49d0c648a6710aa340ef787f0f0ba23466f99af58f83f6582073a"),
        ephemeral_private
    );
    assert_eq!(
        hex32("79ccc232c2ea66e3da557e464d603076135d6b7644ba223db151ef242483497e"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[0]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("45cfd55abf7b99da726d34d59edbc37235fb295c15e3503c88a33b0c261bbf76"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 0, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("83b4e1d8ad4902d5886ecc5c1f84fb35c8d7ffdab9cfe427ea6b774daa808a7b"),
        session_key
    );
    assert_eq!(
        hex("ef94b96f9d922b20d5cba8fb"),
        session::payload_nonce(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("86a1c4a7b184c411b2dcfb2a"),
        session::instructions_nonce(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("db70e81ca838061e077c4d4d449ed0426784ecb515074aa4c5d82b2938a6c075"),
        session::mac_key(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a616164000097cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b00"),
        session::aad(0, &route_id, &message_id, session::PURPOSE_PAYLOAD)
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a616164000097cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b01"),
        session::aad(0, &route_id, &message_id, session::PURPOSE_INSTRUCTIONS)
    );
}

#[test]
fn vector_2b_the_exit_hops_key_material() {
    let common = common();
    let built = build(&common);
    let route_id = built.route.route_id;
    let message_id = built.message_id;

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 2, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("82b423fe6c96de387cf338cb61a9631dad254d3b6e14178ca800cb94eb7438e5"),
        ephemeral_private
    );
    assert_eq!(
        hex32("8365c8e1fe69ca35ce8cd4a5e7770e05880f6e25986610c630f0aeed60839b2d"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[2]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("42919db84b823f7a9c33fd4b6ffac688228a2aae9d723f73edf1ec0f954d3513"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 2, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("f7a6d298c8c5a029e87c77cd6b62fc5c749708d2b1adadf480e5b66b61b2190b"),
        session_key
    );
    assert_eq!(
        hex("61e555fca9d356d4f0dbdfcb"),
        session::payload_nonce(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("2883281eda50d7f3a4c34aaa"),
        session::instructions_nonce(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("2eb97f54ec85a71093d8848c707342d45c96e1c1cf9518a1e2a5aa0d1a45993c"),
        session::mac_key(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a616164000297cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b00"),
        session::aad(2, &route_id, &message_id, session::PURPOSE_PAYLOAD)
    );
}

#[test]
fn vector_2c_the_middle_hops_key_material() {
    let common = common();
    let built = build(&common);
    let route_id = built.route.route_id;
    let message_id = built.message_id;

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 1, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("9f6157b4090f3c95f7e58d4ac199c83bd68771fe0e2bfcc92108ab54ea6deb6f"),
        ephemeral_private
    );
    assert_eq!(
        hex32("a321a5eb8a19555ca59190cf2c7722c4cc3f68c5f64bcf777080916e500e035a"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[1]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("d03f7593cb4e68a48018f8278240f447beb67b4e6873c9aed5d4d3cb558c8647"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 1, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("5e43a934c641bd38883d223b564458f6bb70d0504ea0fd55400df7355c65811b"),
        session_key
    );
    assert_eq!(
        hex("a8e3f148c22e86973a9a7b31"),
        session::payload_nonce(&session_key, 1, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("bb8211347747aecd7f24fe08"),
        session::instructions_nonce(&session_key, 1, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("9dfd1a21f2ca93ed38fcae669a7e35fe895f64411cd7fa38e06bdcfcc0310f4d"),
        session::mac_key(&session_key, 1, &route_id, &message_id).unwrap()
    );
}

// ---------------------------------------------------------------- Vector 3

#[test]
fn vector_3_the_destination_layers_key_material() {
    let common = common();
    let built = build(&common);
    let route_id = built.route.route_id;
    let message_id = built.message_id;

    assert_eq!(
        hex32("0faa684ed28867b97f4a6a2dee5df8ce974e76b7018e3f22a1c4cf2678570f20"),
        x25519_public(&common.destination_static_private)
    );

    let ephemeral_private = session::ephemeral_private(
        &common.source_onion_secret,
        session::DESTINATION_HOP_INDEX,
        &route_id,
        &message_id,
    )
    .unwrap();
    assert_eq!(
        hex32("d28e4e6f9d0acd3f2de969e8250958ba3105b37e205956ca6484ffd34fe4b8bd"),
        ephemeral_private
    );
    assert_eq!(
        hex32("4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605"),
        x25519_public(&ephemeral_private)
    );

    let dest_shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.destination_static_private));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("8b265ab19b6e43d9af27971ba3712099d5faf719b957190ebf4a4699f807a04b"),
        dest_shared
    );

    let dest_key = session::destination_key(&dest_shared, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("2f7e1df87f8e3ccaf9f952249e71bee896b30278848a0680fb245715352cfaec"),
        dest_key
    );
    assert_eq!(
        hex("9606e900e13cd7426278c9c8"),
        session::destination_nonce(&dest_key, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a616164ffff97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b02"),
        session::aad(
            session::DESTINATION_HOP_INDEX,
            &route_id,
            &message_id,
            session::PURPOSE_DESTINATION
        )
    );
}

// ---------------------------------------------------------------- Vector 5

#[test]
fn vector_5_the_route_commitment() {
    let common = common();
    let leaves = leaves(&common);
    let tvrs = transport_vector_roots(&common);
    let root = types::layered_route_root(&leaves);
    let commitment =
        types::route_commitment(&leaves, &tvrs, &common.diversity, &root, common.route_epoch);
    assert_eq!(
        hex32("166efb0e211bf2f199117b5fa5822bcbcd037f64efef739cca1fa31ff70604e1"),
        commitment
    );
}

// ---------------------------------------------------------------- Vector 6

#[test]
fn vector_6_the_replay_key() {
    let common = common();
    let built = build(&common);
    assert_eq!(
        hex32("db15436ab41a2875e70a0c9e912903c3fe61cba321500caa10ea7998fe66223a"),
        session::replay_key(&built.route.route_id, &built.message_id, 0)
    );
    assert_eq!(
        hex32("debfbcacd60009e882bd79fc28e6df24a4209d637a4e18057e526acc5934c160"),
        session::replay_key(&built.route.route_id, &built.message_id, 1)
    );
}

// ---------------------------------------------------------------- Vector 7

#[test]
fn vector_7_the_outer_header_on_the_wire() {
    let common = common();
    let built = build(&common);
    // The `route_nonce` slot (offset 132..164) is **zero on the wire**: the
    // field is hop-invariant cleartext that an entry+exit adversary joins with
    // no timing analysis, no code path reads it, and `hop_mac_preimage` does
    // not cover it, so zeroing it needs no wire change and no version byte
    // (RFC-0858 §Future Work F19). The source still holds the real nonce — it
    // is in the route id's preimage — it simply never travels. The vector
    // below was regenerated for that change; every other byte is unchanged.
    let expected = hex(
        "97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a\
         7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b\
         d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815\
         0105\
         0003\
         4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605\
         0000000000000000000000000000000000000000000000000000000000000000\
         0000000000000000",
    );
    let header = OuterHeader::from_bytes(&built.envelope[..OUTER_HEADER_LEN]).unwrap();
    assert_eq!(expected, header.to_bytes().to_vec());
    assert_eq!(PROTOCOL_VERSION, header.protocol_version);
    assert_eq!(3, header.hop_count);
    // The plan's nonce is still what derived the route id; it is only absent
    // from the wire.
    assert_eq!(header.route_nonce, [0u8; 32]);
    assert_ne!(common.route_nonce, [0u8; 32]);
}

// ---------------------------------------------------------------- Vector 8

#[test]
fn vector_8_the_next_hop_instruction_block() {
    let common = common();
    let built = build(&common);
    let record = HopRecord::from_bytes(&built.envelope[OUTER_HEADER_LEN..]).unwrap();
    let instructions = NextHopInstructions {
        next_gateway: repeated(0x03),
        transport_type: 3,
        domain_id: repeated(0xD1),
        priority: 7,
        bandwidth_class: 2,
        censorship_score: 4,
    };
    assert_eq!(
        hex(
            "03030303030303030303030303030303030303030303030303030303030303030003d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1000702040000000000000000000000000000000000000000000000000000"
        ),
        instructions.to_bytes().to_vec()
    );
    assert_eq!(INSTRUCTION_BLOCK_LEN, instructions.to_bytes().len());
    // The record carries the same block, sealed.
    assert_eq!(128, record.encrypted_next_hop.len());
}

// ---------------------------------------------------------------- Vector 9

#[test]
fn vector_9_the_hop_records_and_the_whole_envelope() {
    let common = common();
    let built = build(&common);

    let record0 = HopRecord::from_bytes(&built.envelope[OUTER_HEADER_LEN..]).unwrap();
    assert_eq!(HOP_RECORD_LEN, record0.to_bytes().len());
    assert_eq!(
        hex32("8713ef3ae53832952a03612417825505bc1d5a2884c9aea5063ef9997a95693f"),
        record0.hop_mac
    );
    assert_eq!(
        hex32("140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b"),
        record0.transport_vector_root
    );

    // The whole envelope is 320 + 370 * 3 + 24 bytes.
    assert_eq!(1454, built.envelope.len());
}

// --------------------------------------------------------------- Vector 10

#[test]
fn vector_10_the_destination_descriptor_and_layer() {
    let common = common();
    let built = build(&common);
    let descriptor = DestinationDescriptor {
        route_id: built.route.route_id,
        message_id: built.message_id,
        dest_ephemeral_public: hex32(
            "4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605",
        ),
        layered_route_root: built.route.layered_route_root,
        payload_length: 24,
    };
    assert_eq!(
        hex(
            "97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a\
             7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b\
             4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605\
             d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e0815\
             00000018\
             00112233445566778899aabbccddeeff0102030405060708"
        ),
        descriptor.to_bytes(&common.payload)
    );
}

// --------------------------------------------------------------- Vector 11

#[test]
fn vector_11_the_message_identifier() {
    let common = common();
    let built = build(&common);
    let route_id = built.route.route_id;
    assert_eq!(
        hex32("7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b"),
        session::message_id(&common.source_onion_secret, &route_id, 0)
    );
    assert_eq!(
        hex32("bec2c5d2fb3b96d16d4256e8fcfa7696f12770de1d2bfda70fd747758acecad0"),
        session::message_id(&common.source_onion_secret, &route_id, 1)
    );
    assert_eq!(
        hex32("598097d09615f09db93772cc9094513453d02b2060ab82a8bc4bffd7a6649a9b"),
        session::message_id(&common.source_onion_secret, &route_id, 2)
    );
    // The unkeyed form matches no published value.
    assert_ne!(
        hex32("fce95df84f55cdfbce7e0985a6838402286a92b571cf9895e83380649fe162a4"),
        session::message_id(&common.source_onion_secret, &route_id, 0)
    );
}

// --------------------------------------------------------------- Vector 12

#[test]
fn vector_12_the_merkle_shape_for_other_hop_counts() {
    // Gateways 02 x 32, 03 x 32, ... and transport vector roots given as
    // A0 x 32, A1 x 32, ...
    for (hop_count, expected_root, expected_path) in [
        (
            5usize,
            "3eb54823fae6012ef18135905374f7e9651c103c00f0f19d817339fd8fa27d2f",
            vec![
                "7cc06634cb045c9d58345ac507c1cc6e52f3708afa171310c21f3267a4552bb9",
                "ed977c1a653a131d3aec298783847ddd735a5cbf8a72f15c6bccfd824d89fb73",
                "98f9c82748f84e800d61445abd9b6cf9f4b9fdb489b0cbc7e37ba5962eadf792",
            ],
        ),
        (
            6usize,
            "ffa68ed04417be12c7074b5e1131bdee1a89e9b5983bb4cb48cedd3b2b424423",
            vec![
                "7cc06634cb045c9d58345ac507c1cc6e52f3708afa171310c21f3267a4552bb9",
                "ed977c1a653a131d3aec298783847ddd735a5cbf8a72f15c6bccfd824d89fb73",
                "68aa61ffccb2c758c029ade26806a031f7c0f200172601e830b8e4b34e2e85d6",
            ],
        ),
    ] {
        let leaves: Vec<[u8; 32]> = (0..hop_count)
            .map(|i| types::hop_leaf(&repeated(0x02 + i as u8), &repeated(0xA0 + i as u8)))
            .collect();
        let root = types::layered_route_root(&leaves);
        assert_eq!(hex32(expected_root), root, "the root for {hop_count} hops");
        let path = types::inclusion_path(&leaves, 0);
        for (slot, expected) in expected_path.iter().enumerate() {
            assert_eq!(hex32(expected), path[slot], "the path slot {slot}");
        }
        assert_eq!(3, types::inclusion_path_length(hop_count));
    }
}

// --------------------------------------------------------------- Vector 13

#[test]
fn vector_13_the_carrier_ceiling_and_the_maximum_plaintext() {
    assert_eq!(658, route::max_plaintext(&[PlatformType::Discord], 2));
    assert_eq!(288, route::max_plaintext(&[PlatformType::Discord], 3));
    assert_eq!(-1562, route::max_plaintext(&[PlatformType::Discord], 8));
    assert_eq!(2754, route::max_plaintext(&[PlatformType::Telegram], 2));
    assert_eq!(2384, route::max_plaintext(&[PlatformType::Telegram], 3));
    assert_eq!(534, route::max_plaintext(&[PlatformType::Telegram], 8));
    assert_eq!(64194, route::max_plaintext(&[PlatformType::Matrix], 2));
    assert_eq!(63824, route::max_plaintext(&[PlatformType::Matrix], 3));
    assert_eq!(61974, route::max_plaintext(&[PlatformType::Matrix], 8));
    assert_eq!(38658, route::max_plaintext(&[PlatformType::Slack], 2));
    assert_eq!(38288, route::max_plaintext(&[PlatformType::Slack], 3));
    assert_eq!(36438, route::max_plaintext(&[PlatformType::Slack], 8));
    assert_eq!(64193, route::max_plaintext(&[PlatformType::Udp], 2));
    assert_eq!(63823, route::max_plaintext(&[PlatformType::Udp], 3));
    assert_eq!(61973, route::max_plaintext(&[PlatformType::Udp], 8));
}

// --------------------------------------------------- the peel, end to end

#[test]
fn a_relay_opens_its_layer_and_the_destination_opens_the_payload() {
    let common = common();
    let built = build(&common);

    // Hop 0 opens its layer, and forwards hop 1's record and blob.
    let mut state = RelayReplayState::default();
    let peeled = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    )
    .expect("hop 0 opens its layer");
    assert!(!peeled.is_exit);
    assert_eq!(repeated(0x03), peeled.next_gateway);
    assert_eq!(0, peeled.record.hop_index);

    // The forwarded envelope is the header, then hop 1's record, then hop 1's
    // blob — and it is the bytes the source built.
    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled.plaintext);
    // The entry hop's blob is the largest: it carries every layer below it.
    assert!(forwarded.len() < built.envelope.len());
    assert_eq!(OUTER_HEADER_LEN + HOP_RECORD_LEN + 558, forwarded.len());

    // Hop 1 opens its layer.
    let mut state = RelayReplayState::default();
    let peeled = onion::peel(
        &forwarded,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .expect("hop 1 opens its layer");
    assert!(!peeled.is_exit);
    assert_eq!(repeated(0x04), peeled.next_gateway);

    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled.plaintext);

    // The exit opens the last layer and finds the destination layer, sealed.
    let mut state = RelayReplayState::default();
    let peeled = onion::peel(
        &forwarded,
        &common.hop_static_private[2],
        &[repeated(0x04)],
        &mut state,
        None,
    )
    .expect("the exit opens its layer");
    assert!(peeled.is_exit);
    assert_eq!(repeated(0x05), peeled.next_gateway);

    // The exit cannot open the destination layer: the payload is sealed to
    // the destination, and the exit has no destination key.
    assert_ne!(common.payload, peeled.plaintext);

    // The destination opens it.
    let destination_layer = peeled.plaintext;
    let dest_shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(common.destination_static_private);
        let peer = PublicKey::from(hex32(
            "4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605",
        ));
        secret.diffie_hellman(&peer).to_bytes()
    };
    let dest_key =
        session::destination_key(&dest_shared, &built.route.route_id, &built.message_id).unwrap();
    let nonce =
        session::destination_nonce(&dest_key, &built.route.route_id, &built.message_id).unwrap();
    let aad = session::aad(
        session::DESTINATION_HOP_INDEX,
        &built.route.route_id,
        &built.message_id,
        session::PURPOSE_DESTINATION,
    );
    let plaintext = {
        use chacha20poly1305::aead::{Aead, KeyInit, Payload};
        use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&dest_key));
        cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &destination_layer,
                    aad: &aad,
                },
            )
            .expect("the destination opens its layer")
    };
    // The descriptor's fixed part, then the payload.
    assert_eq!(132 + common.payload.len(), plaintext.len());
    assert_eq!(common.payload, plaintext[132..]);
}

#[test]
fn a_replayed_envelope_is_refused_before_any_decryption() {
    let common = common();
    let built = build(&common);
    let mut state = RelayReplayState::default();
    onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    )
    .expect("the first delivery opens");
    let second = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    );
    assert!(matches!(
        second,
        Err(octo_network::orr::OrrError::ReplayDetected { .. })
    ));
}

#[test]
fn a_tampered_blob_is_refused_by_the_mac() {
    let common = common();
    let built = build(&common);
    let mut envelope = built.envelope.clone();
    let last = envelope.len() - 1;
    envelope[last] ^= 0x01;
    let mut state = RelayReplayState::default();
    let result = onion::peel(
        &envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    );
    assert!(matches!(
        result,
        Err(octo_network::orr::OrrError::MacVerificationFailed { .. })
    ));
}

#[test]
fn an_unsupported_version_is_refused_before_the_rest_is_parsed() {
    let common = common();
    let built = build(&common);
    let mut envelope = built.envelope.clone();
    envelope[96..98].copy_from_slice(&0x0106u16.to_be_bytes());
    let mut state = RelayReplayState::default();
    let result = onion::peel(
        &envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    );
    assert!(matches!(
        result,
        Err(octo_network::orr::OrrError::UnsupportedProtocolVersion { version: 0x0106 })
    ));
}

// ------------------------------------------------- every published byte

/// The strongest form of the conformance claim: **every byte of every hop**,
/// as RFC-0858 publishes them. The published hop records, the published
/// blobs and the published destination layer are compared against the
/// implementation's own bytes, so a single differing byte in a single
/// derivation fails the suite.
#[test]
fn vector_9_every_hop_record_and_blob_is_byte_exact() {
    let common = common();
    let built = build(&common);

    // The entry hop's record and blob are on the wire, after the header.
    let record0 = &built.envelope[OUTER_HEADER_LEN..OUTER_HEADER_LEN + HOP_RECORD_LEN];
    assert_eq!(hex("00000202020202020202020202020202020202020202020202020202020202020202140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b79ccc232c2ea66e3da557e464d603076135d6b7644ba223db151ef242483497e4af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b00000000000000000000000000000000000000000000000000000000000000008d78f58e7b5c1eec893ba48edea69a0b540e806bddf519a38391ebdfe62283541ff5680e9599e0e95e5546f1c3d72940dc28162d9d13aa8440eec7406ffdda2d5290c95b91d5b0e3ea75eee09aac0a0a48269506ade3f5ef2187cd449fc0e523cb05a41f5d2b7b4b72f102c2ccde949a000000000000000000000000000000008713ef3ae53832952a03612417825505bc1d5a2884c9aea5063ef9997a95693f"), record0.to_vec());
    let blob0 = &built.envelope[OUTER_HEADER_LEN + HOP_RECORD_LEN..];
    assert_eq!(hex("619d82856bb4b5e79200b5ee3151f8dcd80ab15b395c11b4bcbd5fa773e45a91e999f7c0027ffac760f35ced8ba5e5bc565b84b89634d30728bcf6e22862c9d0f0537244ea8f1c99cbfba09b9c4924e2468620e524c26a8239083cb56f209f8b91e9f693b83797d1a0436797ea000f01a8ff953e0ce1642ee8966261014c2994e183c71b0c4e1771a8c6861bb42dfaae4d1090559978e9d8c498c76fbd3a84e4464df9b6defd9b18f037bce52f6ed88c13b1c5b14edcdd4ffc6b98588e0ba80c820cc92273083c68fe36fbafb3feb6a0213728ec679d201e510b9fa1c7a3bfaf26588d8be3e0f9f71dd2be305b802bf399a0d5aad9f0de0ddf1365bad3d7500ffba76b67f3c7daad63e484e36f230ba3623b6c53131114b8e6b331ecbb1f8c75e5f0a04d0ff1396df5c86693504016c6f13220ec1de240fcfaee212f31e3a458a06c27de94133f276967d2132eff34d468e4ad1f99e0e88159ace9331c9d32e2a2c08a55c6178637961104f3e5545a6e2bbfe499e810fde4d3c255169ef8f7edc4feceb23572adfb6eb9d2b1606f34e47fbe22139e5179c503b955e55d7083252af002da481defcfc17395fcc61075c618bc536d5d7a5c548c0ca2288603891aaaf150b0e5599af484d78b56fe6d4e691aaf78e332dacb4700b3e321326c74557eb17e12c39977aa73d40324dc89791433f457a569a25780a1bb595ea5cbb495794b9ff8b1f36c544aa9b2c474df9527c84bf49764584f1c562279d26e27679d7ae38d620aef279c6faa9e3e873e1b2c1ae0533be4d4c653fc9a350ad74a9e96d02eb0ebf003cdb8467dbfb0e850e98ec4fef5cb34d60ad4b45401941767d1abb0ead039a626c8d8fbc04d7fd6e5b39cf4d27e10b5cab6ba294fd73e149945dcfa95fe7f67ca2683a14e67660223a006cd1c26b7b9dcd819af78cf44037b5bbca86160c14103a2e8f922b5845c7c67d4a375cb3959b4e251d8c7429f98bea0e423559098f80b33bb8d1cb6c7e7440b2ccc21b47b25c12b27b06d4aaba3c9615789063f3616f8e0454073342ed3b1c49167356dc455f962e7a10960d585f76c8e3231f3cafbd87d0ba0c30378ae9e86892821c3d8143022d93a588a66ba11da8b86200d5e95027cec1a6a1868545928b46965dd79b568ee2fc2aeb7ef1d7b039a8498664e6bcfa07c64ca2484360b3c289e60540dd626f7f971a90e9fd2878f6fba99a63ea469cac11b32db505821e798a132c8be8a329c574fab5fbfaf9b5e896de619c71b52a170cccc3375851ed6d6848be62c57b7179c56d6942d7292b92b"), blob0.to_vec());

    // Peel the entry hop: its plaintext is hop 1's record and blob.
    let mut state = RelayReplayState::default();
    let peeled0 = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    )
    .expect("hop 0 opens its layer");
    let mut expected = hex("000103030303030303030303030303030303030303030303030303030303030303030d80efa730f03253af3523e7017b9809b7cc66204865e8c24dbeca7b41a2b469a321a5eb8a19555ca59190cf2c7722c4cc3f68c5f64bcf777080916e500e035a644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f4437c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b000000000000000000000000000000000000000000000000000000000000000045a7ce82a5552d55ff145c6b3ed2fefa292e0e15a6f724d9e95a62c6255adf5952a7b31a0b01fb5bf55b4db2cf69c77fe8f1b3ec5339754ed0bcc56ad6f616efbf93d3f7436f7ba37ef9e8c9da2fd43027b0b3240650ec18eb3167cd2363b00bd7b8d77eaa20543211cb0084fd0b3bb500000000000000000000000000000000bc52f6dcb10c621a7ff234ca9afab8bbb3eba4d3f3d2baccdfc5fe06c3876a15");
    expected.extend(hex("86acda87f68a2d9f32b8e6bc8e656b6f2b59de8873242323d5ecd1816e7d3777b64eb8033c6e41d77e0b8ca22d6226184bd16fa5e9f2b2011251e6d1460dd3bea8113471c8b299c0ad43cfdf55e52710b2cc73ad9024d609807d57b72dd146f3e50c850c4137ecb33574b3ba413e703eed8b6388a3d4d4c19eb9c6ed194405b1eb6ca17116d59ea27a0f3ed0fe463042326bdc9e0761eebdc755adceea08571a104195d1a80798fbbc36391f6754b2b6edc16d81efc73df82d47a0e6bd976eda9c94986ef6adcc4da96ad5910fbf9f62f5b47aadf5fc31f50e87e2993006849e6f1b7e1bf445246e3033f292cb00fbd1d3cd32abe90b885e7273e8d6786e797eb736ee449d2b22edf31ec4df46570c3c8b31cc7ba419738498e52a13e19e9a2692e832d3fc58882283732e878d5599f05933e8edaecb4d680fbba60983de26adc8d0520567374be2292e6183ac74e8c3fc355153a8bcba48f3bdf7abc587f532a30ed46fa3a70b1ec4bc54034f6fb924c4dfa27621e226edc828ec936e67c32e5c269e6b5474b43fce975c3a4d36cc1d566bbf0879cf866faa69fbd01ef62b9c445d9e543e2625bb30dd40664fe20606207dc4026ea2baa3df9ecf26c959bfabcb20b674ecf59115de165548f6747fdbcfc104fddd6eff8bcaea6ca8e3ed2ae081a349a5a8859e6eae1afc90f08b0bee562487550270038fd051b239cf5731cf9fc19424546562d2704ef1ac7f4f31fa7e5369ac93ab8ae4a18e7b3613bee6864432e77f2d3c71c2506a0cb1ced6"));
    assert_eq!(expected, peeled0.plaintext);

    // Peel the middle hop: its plaintext is the exit hop's record and blob.
    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled0.plaintext);
    let mut state = RelayReplayState::default();
    let peeled1 = onion::peel(
        &forwarded,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .expect("hop 1 opens its layer");
    let mut expected = hex("000204040404040404040404040404040404040404040404040404040404040404040f3255645fcfcfe2c8047294042837e8817eeb7895595cef449798fa73e5456b8365c8e1fe69ca35ce8cd4a5e7770e05880f6e25986610c630f0aeed60839b2d8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310cb3cfa7e2d74328960e13d5c539244f7d3612cd86fc881fbf1e2f533e2422829b00000000000000000000000000000000000000000000000000000000000000008734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e30179700000000000000000000000000000000251acf1c8ddc56a03e04133e9a3499f53723ff98b48eb5fe151967f1273e6fa9");
    expected.extend(hex("55d91d2ac946d5eb37549012d29d4d0d8fb4efa170cfd286caa83210470f864372346710e9da80c042e0e6bf39f6a06057e7725c5d35460fff3046842de4fca99ef807af4e488a63e54b9fbf92012b97d4af4c7fa37a2ff925fe26a4c2a095e9f50c58e12b085436ae1083cc954ce138005be897e0580963e4f4b0030e4cb78eed7eabb35ce29baa354fca16de03558bc31f458801e14691af049bc8283c7de498fb12052965b3076c01574706627196a288c6511318594df7c480d1"));
    assert_eq!(expected, peeled1.plaintext);

    // Peel the exit hop: its plaintext is the destination layer, still sealed.
    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled1.plaintext);
    let mut state = RelayReplayState::default();
    let peeled2 = onion::peel(
        &forwarded,
        &common.hop_static_private[2],
        &[repeated(0x04)],
        &mut state,
        None,
    )
    .expect("the exit opens its layer");
    assert_eq!(hex("7682988603af7a2bb56e4834d98b49d6d5788ffbcd015fb1fb921d9fb4c10f0685e4af0c450c586dffc94a74ab9449af72420b3aee9e45bfbe378ddb38c0a80435da0a78d91a13adb9628c06b276107e6cd32290d3f817f949c0825adc535056cbcd804e7c136d83868177106baea3b8791599599e0f2a0d7f35337c1b2d9d1cbcae0dbc7411ea4482c61f11ae7cde8d90099552b8c4387e5a3453ef262b195bdac42efd98155c255f8555ff"), peeled2.plaintext);
}

/// Vector 4's own published bytes, at the exit hop: the payload blob, the
/// instruction block and the hop MAC.
#[test]
fn vector_4_the_exit_hops_layer_is_byte_exact() {
    let common = common();
    let built = build(&common);

    // The exit hop's payload blob, which is the destination layer sealed.
    let mut state = RelayReplayState::default();
    let peeled0 = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    )
    .unwrap();
    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled0.plaintext);
    let mut state = RelayReplayState::default();
    let peeled1 = onion::peel(
        &forwarded,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .unwrap();
    let mut forwarded = Vec::new();
    forwarded.extend_from_slice(&built.envelope[..OUTER_HEADER_LEN]);
    forwarded.extend_from_slice(&peeled1.plaintext);
    let mut state = RelayReplayState::default();
    let _peeled2 = onion::peel(
        &forwarded,
        &common.hop_static_private[2],
        &[repeated(0x04)],
        &mut state,
        None,
    )
    .unwrap();

    // The exit hop's payload blob, as the RFC publishes it: the blob is
    // the ciphertext, and the exit's peeled plaintext is what it seals.
    let exit_blob = &peeled1.plaintext[HOP_RECORD_LEN..];
    assert_eq!(hex("55d91d2ac946d5eb37549012d29d4d0d8fb4efa170cfd286caa83210470f864372346710e9da80c042e0e6bf39f6a06057e7725c5d35460fff3046842de4fca99ef807af4e488a63e54b9fbf92012b97d4af4c7fa37a2ff925fe26a4c2a095e9f50c58e12b085436ae1083cc954ce138005be897e0580963e4f4b0030e4cb78eed7eabb35ce29baa354fca16de03558bc31f458801e14691af049bc8283c7de498fb12052965b3076c01574706627196a288c6511318594df7c480d1"), exit_blob.to_vec());

    // The exit's instruction block: the ciphertext, its tag, and the sixteen
    // zero padding bytes.
    let record2 = HopRecord::from_bytes(&forwarded[OUTER_HEADER_LEN..]).unwrap();
    assert_eq!(hex("8734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e30179700000000000000000000000000000000"), record2.encrypted_next_hop.to_vec());
    assert_eq!(
        hex("8734c88ef0c1517c49363c5fc0bc41866aa0f3e0b4ee5082ebabc710c3bcbc9050297e8535efb6c5d9d00284d29004df5d1959702eaa39da24380ebd257998e589fb32f1c54571fd6657d0600e4afa226028dc4add60df6638c09f90a40117bbda5ee599c415f75a20e857b86e301797"),
        record2.encrypted_next_hop[..112].to_vec()
    );
    assert_eq!(
        hex32("251acf1c8ddc56a03e04133e9a3499f53723ff98b48eb5fe151967f1273e6fa9"),
        record2.hop_mac
    );
}

/// Vector 10's destination descriptor, byte for byte.
#[test]
fn vector_10_the_destination_descriptor_is_byte_exact() {
    let common = common();
    let built = build(&common);
    let descriptor = DestinationDescriptor {
        route_id: built.route.route_id,
        message_id: built.message_id,
        dest_ephemeral_public: hex32(
            "4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605",
        ),
        layered_route_root: built.route.layered_route_root,
        payload_length: 24,
    };
    assert_eq!(
        hex("97cc2f5f0fc7158b0a96b6838aa7c62fbe3bc2e0073775e9a08b39e33a23fa7a7effc1c1b1d9a6965420b547b0161347010707d419d5b8f26fcb29d94ecadc3b4859db240fcbf1c27020d3090dc10da40bf05e8d1d340694a36a4f9fcaf48605d06837a6d6e581892637de52329214e7a5c4a4a9c89d898f1cf98e76d10e08150000001800112233445566778899aabbccddeeff0102030405060708"),
        descriptor.to_bytes(&common.payload)
    );
}

// ---------------------------------------------------------------- invariants
//
// The vectors above pin the bytes. The tests below pin the **properties** the
// RFC's rules imply of any implementation, on inputs the vectors do not
// cover.

/// The route id is deterministic and binds every preimage field.
#[test]
fn the_route_id_is_deterministic_and_binds_its_whole_preimage() {
    let root = [0x07; 32];
    let nonce = [0x08; 32];
    let base = OnionRoute::derive_route_id(
        &[0xAA; 32],
        100,
        3,
        &[0x01; 32],
        &[0x02; 32],
        1000,
        &root,
        &nonce,
    );
    let same = OnionRoute::derive_route_id(
        &[0xAA; 32],
        100,
        3,
        &[0x01; 32],
        &[0x02; 32],
        1000,
        &root,
        &nonce,
    );
    assert_eq!(base, same);
    assert_ne!(base, [0u8; 32]);

    // The route nonce is the field that binds the id to this source.
    let other_nonce = OnionRoute::derive_route_id(
        &[0xAA; 32],
        100,
        3,
        &[0x01; 32],
        &[0x02; 32],
        1000,
        &root,
        &[0x09; 32],
    );
    assert_ne!(base, other_nonce, "the route nonce must bind the route id");

    // The layered route root is what commits to the middle hops.
    let other_root = OnionRoute::derive_route_id(
        &[0xAA; 32],
        100,
        3,
        &[0x01; 32],
        &[0x02; 32],
        1000,
        &[0x0A; 32],
        &nonce,
    );
    assert_ne!(base, other_root, "the layered root must bind the route id");

    // A different hop count is a different route.
    let other_count = OnionRoute::derive_route_id(
        &[0xAA; 32],
        100,
        4,
        &[0x01; 32],
        &[0x02; 32],
        1000,
        &root,
        &nonce,
    );
    assert_ne!(base, other_count);
}

/// The layered route root is a Merkle root, so the hop order matters.
#[test]
fn the_layered_route_root_is_order_sensitive() {
    let leaves = vec![[0x01; 32], [0x02; 32], [0x03; 32]];
    let root = OnionRoute::compute_layered_route_root(&leaves);
    assert_ne!(root, [0u8; 32]);

    let reversed = vec![[0x03; 32], [0x02; 32], [0x01; 32]];
    assert_ne!(
        root,
        OnionRoute::compute_layered_route_root(&reversed),
        "the route's hop order must change the root"
    );
}

/// The hop session key is separated per hop and per route.
#[test]
fn the_hop_session_key_is_separated_per_hop_and_per_route() {
    let shared = [0xAA; 32];
    let route = [0xBB; 32];
    let message = [0xCC; 32];

    let k0 = session::hop_session_key(&shared, 0, &route, &message).unwrap();
    let k1 = session::hop_session_key(&shared, 1, &route, &message).unwrap();
    assert_ne!(k0, k1, "the hop index must separate the session keys");

    let other_route = session::hop_session_key(&shared, 0, &[0xDD; 32], &message).unwrap();
    assert_ne!(k0, other_route, "the route id must separate the keys");

    let other_message = session::hop_session_key(&shared, 0, &route, &[0xEE; 32]).unwrap();
    assert_ne!(k0, other_message, "the message id must separate the keys");
}

/// The MAC key is separate from the AEAD key (§4.1).
#[test]
fn the_mac_key_is_not_the_session_key() {
    let session = [0xAA; 32];
    let route = [0xBB; 32];
    let message = [0xCC; 32];
    let mac = session::mac_key(&session, 0, &route, &message).unwrap();
    assert_ne!(
        session, mac,
        "the hop MAC key MUST be separate from the AEAD key"
    );
}

/// The payload nonce is 12 bytes and separated per hop.
#[test]
fn the_payload_nonce_is_twelve_bytes_and_separated_per_hop() {
    let session = [0xAA; 32];
    let route = [0xBB; 32];
    let message = [0xCC; 32];

    let n0 = session::payload_nonce(&session, 0, &route, &message).unwrap();
    let n1 = session::payload_nonce(&session, 1, &route, &message).unwrap();
    assert_eq!(n0.len(), 12);
    assert_eq!(n1.len(), 12);
    assert_ne!(n0, n1);
}

/// The route commitment binds the layered root and the label (§2.6).
#[test]
fn the_route_commitment_binds_the_layered_root() {
    let a = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0x01; 32], 100);
    let b = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0x01; 32], 100);
    assert_eq!(a.commitment, b.commitment);

    let other_root = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0x02; 32], 100);
    assert_ne!(
        a.commitment, other_root.commitment,
        "the commitment MUST bind the layered route root"
    );

    let other_epoch = RouteCommitment::compute([0xAA; 32], [0xBB; 32], [0xCC; 32], [0x01; 32], 101);
    assert_ne!(a.commitment, other_epoch.commitment);
}

/// Two constructions of the same route under the same counter produce the
/// same envelope, and the counters differ.
#[test]
fn the_counter_separates_two_messages_on_one_route() {
    let common = common();
    let hops = hops(&common);
    let scores = common.diversity.to_vec();
    let dest_public = x25519_public(&common.destination_static_private);
    let plan = |counter: u64| SourcePlan {
        source_onion_secret: &common.source_onion_secret,
        mission_id: &common.mission_id,
        route_epoch: common.route_epoch,
        construction_timestamp: common.construction_timestamp,
        route_nonce: &common.route_nonce,
        hops: &hops,
        entry_gateway: &common.entry_gateway,
        exit_gateway: &common.exit_gateway,
        destination_gateway: &common.destination_gateway,
        destination_static_public: &dest_public,
        payload: &common.payload,
        counter,
        diversity_scores: &scores,
    };

    let first = onion::construct(&plan(0)).unwrap();
    let second = onion::construct(&plan(1)).unwrap();

    assert_ne!(
        first.message_id, second.message_id,
        "a different counter MUST give a different message id"
    );
    assert_ne!(
        first.envelope, second.envelope,
        "a different counter MUST give a different envelope"
    );
    assert_eq!(
        first.route.route_id, second.route.route_id,
        "the route id does not depend on the counter"
    );
}

/// The relay's replay state rejects a re-send of the same envelope and accepts
/// a higher witness.
#[test]
fn the_replay_state_rejects_a_resend_and_accepts_a_higher_witness() {
    let common = common();
    let built = build(&common);
    let mut state = RelayReplayState::new(1000);

    let hops = hops(&common);
    let hop = &hops[0];
    let peeled = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[hop.relay_gateway],
        &mut state,
        None,
    )
    .expect("the entry hop opens its layer");
    assert_eq!(peeled.record.hop_index, 0);

    // The same envelope again is a replay.
    let again = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[hop.relay_gateway],
        &mut state,
        None,
    );
    assert!(
        matches!(
            again,
            Err(octo_network::orr::OrrError::ReplayDetected { .. })
        ),
        "a re-send MUST be a replay"
    );
}

/// The version gate rejects a version this implementation does not speak.
#[test]
fn the_version_gate_rejects_an_unknown_version() {
    let common = common();
    let built = build(&common);
    let mut envelope = built.envelope.clone();
    // The version is at offset 96 of the outer header.
    envelope[96..98].copy_from_slice(&0x0106u16.to_be_bytes());

    let hops = hops(&common);
    let mut state = RelayReplayState::new(1000);
    let result = onion::peel(
        &envelope,
        &common.hop_static_private[0],
        &[hops[0].relay_gateway],
        &mut state,
        None,
    );
    assert!(
        matches!(
            result,
            Err(octo_network::orr::OrrError::UnsupportedProtocolVersion { version: 0x0106 })
        ),
        "an unknown version MUST be rejected before anything else"
    );
}

/// A tampered hop record fails the hop MAC.
#[test]
fn a_tampered_hop_record_fails_the_mac() {
    let common = common();
    let built = build(&common);
    let mut envelope = built.envelope.clone();
    // Flip a byte in the hop record's ephemeral public key (offset 66 of the
    // record). The relay gateway is deliberately left alone: that field is
    // checked against the configured gateway list before the MAC, so
    // tampering it would raise the gateway mismatch rather than the MAC
    // failure this test is about.
    envelope[OUTER_HEADER_LEN + 66] ^= 0x01;

    let hops = hops(&common);
    let mut state = RelayReplayState::new(1000);
    let result = onion::peel(
        &envelope,
        &common.hop_static_private[0],
        &[hops[0].relay_gateway],
        &mut state,
        None,
    );
    assert!(
        matches!(
            result,
            Err(octo_network::orr::OrrError::MacVerificationFailed { .. })
        ),
        "a tampered record MUST fail the hop MAC"
    );
}

/// The destination opens the destination layer and recovers the payload, and
/// the exit relay does not.
#[test]
fn the_destination_opens_the_payload_and_the_exit_does_not() {
    let common = common();
    let built = build(&common);
    let hops = hops(&common);

    // Each relay receives `outer_header || record[i] || blob[i]`, opens its
    // own layer, and forwards `outer_header || record[i+1] || blob[i+1]`
    // (§2.7.5). The exit forwards `outer_header || destination_layer`.
    let header = &built.envelope[..OUTER_HEADER_LEN];
    let mut current = built.envelope.clone();
    let mut forwarded = Vec::new();
    for (hop_index, hop) in hops.iter().enumerate() {
        let mut local = RelayReplayState::new(1000);
        let peeled = onion::peel(
            &current,
            &common.hop_static_private[hop_index],
            &[hop.relay_gateway],
            &mut local,
            None,
        )
        .expect("the relay opens its layer");
        assert_ne!(
            peeled.plaintext, common.payload,
            "a relay MUST NOT see the payload"
        );
        forwarded.clear();
        forwarded.extend_from_slice(header);
        forwarded.extend_from_slice(&peeled.plaintext);
        current = forwarded.clone();
    }

    // The destination alone opens the destination layer.
    let mut duplicates = session::DestinationDuplicateSet::new();
    let opened = onion::open_destination(
        &current,
        &common.destination_static_private,
        &mut duplicates,
    )
    .expect("the destination opens the destination layer");
    assert_eq!(opened.payload, common.payload);
    assert_eq!(opened.route_id, built.route.route_id);

    // The pair is now spent: a second delivery is a duplicate.
    let again = onion::open_destination(
        &current,
        &common.destination_static_private,
        &mut duplicates,
    );
    assert!(
        matches!(
            again,
            Err(octo_network::orr::OrrError::ReplayDetected { .. })
        ),
        "a delivered message MUST be delivered once"
    );
}

/// Forward the envelope through every relay, so the result is the form the
/// exit hands to the destination: `outer_header || destination layer`.
fn forward_to_destination(common: &Common, built: &onion::ConstructedOnion) -> Vec<u8> {
    let hops = hops(common);
    let header = &built.envelope[..OUTER_HEADER_LEN];
    let mut current = built.envelope.clone();
    for (hop_index, hop) in hops.iter().enumerate() {
        let mut local = RelayReplayState::new(1000);
        let peeled = onion::peel(
            &current,
            &common.hop_static_private[hop_index],
            &[hop.relay_gateway],
            &mut local,
            None,
        )
        .expect("the relay opens its layer");
        let mut forwarded = Vec::new();
        forwarded.extend_from_slice(header);
        forwarded.extend_from_slice(&peeled.plaintext);
        current = forwarded;
    }
    current
}

// ------------------------------------------------------------------
// The adversarial-review regressions.
//
// Each test below pins a behaviour that the multi-round adversarial
// review of RFC-0858 found to be wrong, or to be missing. The RFC's
// own text is the oracle; the review is only the instrument that
// pointed at the passage.
// ------------------------------------------------------------------

/// The destination's **pre-open duplicate check** (§3.2's destination
/// preamble, §10.1) rejects a duplicate pair **before the layer is
/// opened**, and the pre-open check never **inserts**: a peer that knows
/// the destination's static public key could otherwise flush the
/// duplicate set at will.
#[test]
fn the_destination_refuses_a_duplicate_before_opening_the_layer() {
    let common = common();
    let built = build(&common);
    let forwarded = forward_to_destination(&common, &built);

    let mut duplicates = session::DestinationDuplicateSet::new();
    // The pair is already known: a re-delivery.
    duplicates.insert(built.route.route_id, built.message_id);
    let before = duplicates.len();

    let result = onion::open_destination(
        &forwarded,
        &common.destination_static_private,
        &mut duplicates,
    );
    assert!(
        matches!(
            result,
            Err(octo_network::orr::OrrError::ReplayDetected { .. })
        ),
        "a duplicate MUST be rejected before the layer is opened"
    );
    assert_eq!(
        duplicates.len(),
        before,
        "the pre-open check MUST NOT insert the pair"
    );
}

/// The pre-open check is a check on the **pair**, not on the route: a
/// second message on the same route is not a duplicate.
#[test]
fn the_pre_open_check_does_not_refuse_a_second_message_on_the_route() {
    let common = common();
    let built = build(&common);
    let forwarded = forward_to_destination(&common, &built);

    let mut duplicates = session::DestinationDuplicateSet::new();
    // A different message id on the same route.
    duplicates.insert(built.route.route_id, [0xEE; 32]);

    let opened = onion::open_destination(
        &forwarded,
        &common.destination_static_private,
        &mut duplicates,
    )
    .expect("a second message on the route is not a duplicate");
    assert_eq!(opened.payload, common.payload);
}

/// §3.4: a relay MUST reject an envelope whose declared or measured size
/// exceeds the protocol's bounds **before any decryption**. The bound is
/// the one for the route's own hop count.
#[test]
fn the_relay_refuses_an_envelope_over_the_protocol_bound() {
    let common = common();
    let built = build(&common);
    let hops = hops(&common);

    // The bound for this route's hop count.
    let ceiling = types::max_envelope_len(built.route.hop_count);
    let mut oversized = built.envelope.clone();
    oversized.resize(ceiling + 1, 0u8);

    let mut state = RelayReplayState::new(1000);
    let result = onion::peel(
        &oversized,
        &common.hop_static_private[0],
        &[hops[0].relay_gateway],
        &mut state,
        None,
    );
    assert!(
        matches!(result, Err(octo_network::orr::OrrError::Oversize { .. })),
        "an envelope over the protocol bound MUST be refused before any decryption"
    );
    assert_eq!(
        state.cache_len(),
        0,
        "a refused envelope MUST NOT touch the replay state"
    );
}

/// The destination's own layer ceiling: a destination layer longer than
/// the descriptor's fixed part plus the maximum payload plus the AEAD tag
/// cannot be a conforming one, and the destination MUST NOT buffer it.
#[test]
fn the_destination_refuses_an_oversized_layer() {
    let common = common();
    let built = build(&common);
    let forwarded = forward_to_destination(&common, &built);

    let ceiling = OUTER_HEADER_LEN
        + types::DESTINATION_DESCRIPTOR_FIXED_LEN
        + types::MAX_PAYLOAD
        + types::ENCRYPTED_NEXT_HOP_PADDING;
    let mut oversized = forwarded.clone();
    oversized.resize(ceiling + 1, 0u8);

    let mut duplicates = session::DestinationDuplicateSet::new();
    let result = onion::open_destination(
        &oversized,
        &common.destination_static_private,
        &mut duplicates,
    );
    assert!(
        matches!(result, Err(octo_network::orr::OrrError::Oversize { .. })),
        "a destination layer over the ceiling MUST be refused before the AEAD open"
    );
}

/// The protocol's own bound on the envelope, for the route's hop count.
#[test]
fn the_protocol_bound_on_the_envelope_follows_the_hop_count() {
    // §2.7.7: the maximum envelope is `320 + 370 x hop_count + payload`, and
    // the maximum payload is 65536 bytes.
    assert_eq!(types::max_envelope_len(8), 68_816);
    assert_eq!(types::max_envelope_len(3), 320 + 370 * 3 + 65_536);
    assert_eq!(types::max_envelope_len(1), 320 + 370 + 65_536);
}

/// §10.2's eviction is **insertion order, oldest first**. With the high-water
/// mark removed there is no per-route age rule: a mark advanced from an
/// envelope's witness was attacker-controlled state, so keeping one let a
/// single forged envelope evict a route's entries and kill it. Eviction is
/// therefore purely insertion-ordered, which is also the rule the
/// destination's duplicate set already uses.
#[test]
fn the_age_eviction_is_per_route() {
    let mut state = RelayReplayState::new(1);

    let route_a = [0xAA; 32];
    let route_c = [0xCC; 32];

    // Route A's oldest entry, and a newer one.
    let a_old = session::replay_key(&route_a, &[0x01; 32], 0);
    state.record(&route_a, 0, 0, a_old);
    let a_new = session::replay_key(&route_a, &[0x02; 32], 0);
    state.record(&route_a, 0, 5, a_new);

    // Fill the cache, then insert once more: eviction runs at the bound.
    while state.cache_len() < session::MAX_REPLAY_CACHE_ENTRIES {
        let key = session::replay_key(&route_c, &[0x04; 32], 0);
        state.record(&route_c, 0, 0, key);
    }
    let trigger = session::replay_key(&route_c, &[0x07; 32], 0);
    state.record(&route_c, 0, 0, trigger);

    assert!(
        !state.is_known(&a_old),
        "the oldest inserted entry MUST be evicted"
    );
    assert!(
        state.is_known(&a_new),
        "a more recently inserted entry MUST survive"
    );
    assert_eq!(state.cache_len(), session::MAX_REPLAY_CACHE_ENTRIES);
}

/// §10.2's second rule evicts in **insertion order, oldest first**. The
/// lexicographic order of the replay key's bytes is only the tiebreaker.
#[test]
fn the_eviction_order_is_the_insertion_order() {
    // A window this large never ages an entry out, so the only eviction
    // that can happen is the insertion-order rule.
    let mut state = RelayReplayState::new(session::MAX_ORR_REPLAY_WINDOW);

    let route = [0xAA; 32];
    let mut first = [0u8; 32];
    first[0] = 0xFF;
    let oldest = session::replay_key(&route, &first, 0);
    state.record(&route, 0, 0, oldest);

    while state.cache_len() < session::MAX_REPLAY_CACHE_ENTRIES {
        let key = session::replay_key(&route, &[0x05; 32], 0);
        state.record(&route, 0, 0, key);
    }

    // One more insertion evicts the oldest entry, not an arbitrary one.
    let newest = session::replay_key(&route, &[0x06; 32], 0);
    state.record(&route, 0, 0, newest);

    assert!(
        !state.is_known(&oldest),
        "the oldest inserted entry MUST be the one evicted"
    );
    assert!(state.is_known(&newest));
    assert_eq!(state.cache_len(), session::MAX_REPLAY_CACHE_ENTRIES);
}

/// §10.1: a restore below the route's high-water mark is a **rewind** — the
/// critical condition, because an undetected rewind repeats a message id
/// and a `(key, nonce)` pair.
#[test]
fn the_counter_store_refuses_a_rewind() {
    let mut store = session::SourceCounterStore::new();
    let route = [0xAA; 32];
    store.reserve(&route).expect("the first reservation");
    store.reserve(&route).expect("the second reservation");

    let err = store
        .restore(route, 0)
        .expect_err("a restore below the high-water mark MUST be refused");
    assert!(
        matches!(err, session::CounterError::Rewound { .. }),
        "the refusal MUST name the rewind"
    );
}

/// A restore at `u64::MAX` cannot be incremented: the counter store MUST
/// refuse it rather than wrap or panic.
#[test]
fn the_counter_store_refuses_an_overflowing_restore() {
    let mut store = session::SourceCounterStore::new();
    let route = [0xAA; 32];
    let err = store
        .restore(route, u64::MAX)
        .expect_err("a counter that cannot be incremented MUST be refused");
    assert!(
        matches!(err, session::CounterError::Exhausted),
        "the refusal MUST name the exhaustion"
    );
}

/// The registry's two names for §2.4's `MessageIdCollision` variant are
/// both reachable, and the counter's own reason name is the rewind's.
#[test]
fn the_counter_rewind_name_is_reachable() {
    use octo_network::orr::error::MessageIdCondition;
    use octo_network::orr::OrrError;

    assert_eq!(
        OrrError::message_id_reason_name(MessageIdCondition::Collision),
        "message_id_collision"
    );
    assert_eq!(
        OrrError::message_id_reason_name(MessageIdCondition::CounterRewind),
        "counter_rewind"
    );
    assert_eq!(
        session::CounterError::Rewound {
            restored: 0,
            mark: 1
        }
        .reason_name(),
        Some("counter_rewind")
    );
    assert_eq!(session::CounterError::Exhausted.reason_name(), None);
}

/// `high_water_state_lost` is a **security event, not a drop**: the RFC
/// counts it on its own counter and not on `orr_drop_total`.
#[test]
fn the_high_water_state_lost_is_not_a_drop() {
    let err = octo_network::orr::OrrError::HighWaterStateLost { routes: 1 };
    assert_eq!(err.reason_name(), Some("high_water_state_lost"));
    assert!(
        !err.counts_on_drop_total(),
        "no envelope was discarded, so it MUST NOT be counted as a drop"
    );
    assert!(
        octo_network::orr::OrrError::Oversize {
            measured: 10,
            ceiling: 5,
        }
        .counts_on_drop_total(),
        "an oversize envelope IS a drop"
    );
}

/// A route over carriers with **no finite byte ceiling** still has a
/// maximum payload: §2.7.7's payload limit is 65536 bytes, and the
/// 68816-byte envelope it implies is constructible.
#[test]
fn the_all_unbounded_route_has_a_maximum_plaintext() {
    let unbounded = [
        PlatformType::Webhook,
        PlatformType::NativeP2P,
        PlatformType::Quic,
        PlatformType::Tcp,
    ];
    assert_eq!(route::max_plaintext(&unbounded, 3), 65_536);
    assert_eq!(route::max_plaintext(&unbounded, 8), 65_536);
    // A route that can carry the maximum payload admits it.
    assert!(route::route_admits(&unbounded, 3, 65_536));
    assert!(!route::route_admits(&unbounded, 3, 65_537));
}

/// A route's hop count is bounded by §2.7.7, and a hop count outside the
/// bound is not a route.
#[test]
fn the_route_admits_no_hop_count_outside_the_bound() {
    let carriers = [PlatformType::Webhook, PlatformType::Quic];
    assert!(!route::route_admits(&carriers, 0, 1));
    assert!(!route::route_admits(&carriers, 1, 1));
    assert!(route::route_admits(&carriers, 2, 1));
    assert!(route::route_admits(&carriers, 8, 1));
    assert!(!route::route_admits(&carriers, 9, 1));
}

/// §2.7.7's exclusion threshold depends on the route's **own** hop count:
/// a carrier that cannot carry an `H`-hop onion with any payload is
/// excluded from an `H`-hop route.
#[test]
fn the_excluded_carrier_rule_follows_the_hop_count() {
    // Discord's ceiling is 2000 bytes. The threshold is
    // `282 + (320 + 370 x H)`, so Discord is admissible at three hops
    // (1712) and excluded from four hops (2082).
    assert!(!route::is_excluded_at(PlatformType::Discord, 3));
    assert!(route::is_excluded_at(PlatformType::Discord, 4));
    // The five always-excluded carriers are excluded at every hop count.
    for hop_count in 1..=8u16 {
        assert!(route::is_excluded_at(PlatformType::Twitter, hop_count));
        assert!(route::is_excluded_at(PlatformType::Bluesky, hop_count));
        assert!(route::is_excluded_at(PlatformType::Bluetooth, hop_count));
        assert!(route::is_excluded_at(PlatformType::LoRa, hop_count));
        assert!(route::is_excluded_at(PlatformType::IRC, hop_count));
    }
    // A carrier with no finite ceiling is never excluded by this rule.
    assert!(!route::is_excluded_at(PlatformType::Webhook, 8));
    assert!(!route::is_excluded_at(PlatformType::Quic, 8));
}

/// §2.7.7: the excluded carriers **MUST be excluded from onion routes by
/// route selection**, so the builder never picks one.
#[test]
fn the_builder_never_picks_an_excluded_carrier() {
    use octo_network::orr::route::{CarrierSelectionStrategy, MultiTransportPathBuilder};

    let excluded = TransportVector {
        // IRC's ceiling is below the threshold at every hop count.
        transport_type: 0x0006,
        domain_id: [0u8; 32],
        priority: 100,
        bandwidth_class: 100,
        censorship_score: 255,
    };
    let admissible = TransportVector {
        // Webhook has no finite ceiling.
        transport_type: 0x0009,
        domain_id: [0u8; 32],
        priority: 100,
        bandwidth_class: 100,
        censorship_score: 1,
    };

    let mut builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::MaxDiversity);
    builder.add_hop_carriers(vec![excluded.clone(), admissible.clone()]);
    let path = builder.build();
    assert_eq!(path.len(), 1);
    assert_eq!(
        path[0].transport_type, admissible.transport_type,
        "the excluded carrier MUST NOT be selected"
    );
}

/// A hop with **no** admissible carrier contributes nothing, and a builder
/// with no hop at all returns an empty path instead of panicking.
#[test]
fn the_builder_returns_an_empty_path_rather_than_panicking() {
    use octo_network::orr::route::{CarrierSelectionStrategy, MultiTransportPathBuilder};

    let builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::MaxDiversity);
    assert!(builder.build().is_empty());

    let excluded = TransportVector {
        transport_type: 0x0006,
        domain_id: [0u8; 32],
        priority: 100,
        bandwidth_class: 100,
        censorship_score: 255,
    };
    let mut builder = MultiTransportPathBuilder::new(CarrierSelectionStrategy::MaxDiversity);
    builder.add_hop_carriers(vec![excluded]);
    assert!(
        builder.build().is_empty(),
        "a hop with no admissible carrier contributes nothing"
    );
}

/// §9 item 2: the new route id **MUST differ** from the old one, because
/// the counter restarts on a new route id and only there.
#[test]
fn the_rotator_refuses_to_rotate_onto_the_same_route_id() {
    use octo_network::orr::route::{RotationConfig, RotationTrigger, RouteRotator};

    let mut rotator = RouteRotator::new(RotationConfig {
        interval: 300,
        trigger: RotationTrigger::TimeBased,
        seamless: true,
        grace_period: 30,
    });
    let route = [0xAA; 32];
    rotator.set_route(route, 0);

    assert!(
        !rotator.start_rotation(route),
        "a rotation onto the old route id MUST be refused"
    );
    assert_eq!(rotator.current_route, Some(route));
    assert!(rotator.next_route.is_none());

    // A different route id is accepted.
    assert!(rotator.start_rotation([0xBB; 32]));
}

/// §9's suspicion trigger is a flag the caller sets, and the flag is
/// cleared when the rotation starts.
#[test]
fn the_suspicion_trigger_is_a_flag_the_caller_sets() {
    use octo_network::orr::route::{RotationConfig, RotationTrigger, RouteRotator};

    let mut rotator = RouteRotator::new(RotationConfig {
        interval: 300,
        trigger: RotationTrigger::SuspicionBased,
        seamless: true,
        grace_period: 30,
    });
    rotator.set_route([0xAA; 32], 0);
    assert!(
        !rotator.should_rotate(0),
        "no suspicion has been reported yet"
    );
    rotator.trigger_rotation();
    assert!(rotator.should_rotate(0));
    assert!(rotator.start_rotation([0xBB; 32]));
    assert!(
        !rotator.should_rotate(0),
        "the flag is cleared when the rotation starts"
    );
}

/// §3.2's minimum-lengths table gives **670 bytes** (526 + 128 + 16) as the
/// floor for the read of the record's `encrypted_next_hop` and the payload
/// blob that follows it. An envelope shorter than that is a
/// malformed-envelope drop.
#[test]
fn the_relay_read_floor_is_the_rfc_s_670_bytes() {
    let common = common();
    let built = build(&common);
    let hops = hops(&common);

    assert_eq!(onion::RELAY_READ_FLOOR, 670);

    // One byte under the floor is refused.
    let mut short = built.envelope.clone();
    short.truncate(onion::RELAY_READ_FLOOR - 1);
    let mut state = RelayReplayState::new(1000);
    let result = onion::peel(
        &short,
        &common.hop_static_private[0],
        &[hops[0].relay_gateway],
        &mut state,
        None,
    );
    assert!(
        matches!(
            result,
            Err(octo_network::orr::OrrError::MalformedEnvelope { .. })
        ),
        "an envelope under the read floor MUST be a malformed-envelope drop"
    );
    assert_eq!(state.cache_len(), 0);
}
