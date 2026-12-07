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
    MAX_HOP_COUNT, MAX_PAYLOAD, MIN_HOP_COUNT, OUTER_HEADER_LEN, PROTOCOL_VERSION,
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
    // F19: a hop's key material is derived from its **own** per-hop
    // ids, so an observer holding one hop's `route_id` cannot recompute
    // another's. The canonical pair no longer reaches any hop's bytes.
    let route_id = session::hop_route_id(&common.source_onion_secret, &built.route.route_id, 0);
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 0, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("fa48e4fa59c1bcafcd65ebd559e84bdbc07543069bf165ef39503680b6f82b29"),
        ephemeral_private
    );
    assert_eq!(
        hex32("76960fe680808bc585c4b8ab63f86d82d8ff64aa15164a5e478f5b37926a1b54"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[0]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("629635632df7382149c9ab07c7c6967f706a77db0cf71a6fcc6fda71d88cf47d"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 0, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("0d737082bbc8d6d90563ec514bbd7249051de33a159c9cf2ccbb2bf6fc0f6764"),
        session_key
    );
    assert_eq!(
        hex("9f6e78aac5ff0269a4c85b1f"),
        session::payload_nonce(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("fd127c92e67f16f531a5118c"),
        session::instructions_nonce(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("899f46c3ba804df5c422b7764210d8880bf11840913ca376de3c0d4ed1ddca57"),
        session::mac_key(&session_key, 0, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a6161640000ce0a66f379a0560dff1a33b64604d005cee03289daf16834801d2a2b7db0e51d270596c45ffd06f00252850ec2f358d6fa1be673e78cef933858ea927a5ac13c00"),
        session::aad(0, &route_id, &message_id, session::PURPOSE_PAYLOAD)
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a6161640000ce0a66f379a0560dff1a33b64604d005cee03289daf16834801d2a2b7db0e51d270596c45ffd06f00252850ec2f358d6fa1be673e78cef933858ea927a5ac13c01"),
        session::aad(0, &route_id, &message_id, session::PURPOSE_INSTRUCTIONS)
    );
}

#[test]
fn vector_2b_the_exit_hops_key_material() {
    let common = common();
    let built = build(&common);
    // F19: a hop's key material is derived from its **own** per-hop
    // ids, so an observer holding one hop's `route_id` cannot recompute
    // another's. The canonical pair no longer reaches any hop's bytes.
    let route_id = session::hop_route_id(&common.source_onion_secret, &built.route.route_id, 2);
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 2, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("d82e705c0c3d6cd46d8086ec09f95efdff0fb73970ced8557f4e4f5bb5392e86"),
        ephemeral_private
    );
    assert_eq!(
        hex32("711921897048647a7bf027e5180371c539af17c9dcf15aff96e16984f8711b7c"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[2]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("56abdcd03b550256a09a491b0f6b92eb44a61bcea3c42bbce67bf28dc0102e39"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 2, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("1e1df7ea297676d8b215098925415e3574a739d876e3f22174a361f2f6d1dfea"),
        session_key
    );
    assert_eq!(
        hex("5163ad374112ec25acc0fb4f"),
        session::payload_nonce(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("672984f28a02a879b295e7f0"),
        session::instructions_nonce(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("b4979b479060efc88d48574384e436a7b3fbb23e73632ff4601440ec0b9a7e16"),
        session::mac_key(&session_key, 2, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a6161640002983298050bcdcc89308d18080cd69f8bb111b7123f986ea73ede693191c8926b04b83da9c3a2700cbd171998e4c9a86ed61cdc4284efee63d069544af8acbbd500"),
        session::aad(2, &route_id, &message_id, session::PURPOSE_PAYLOAD)
    );
}

#[test]
fn vector_2c_the_middle_hops_key_material() {
    let common = common();
    let built = build(&common);
    // F19: a hop's key material is derived from its **own** per-hop
    // ids, so an observer holding one hop's `route_id` cannot recompute
    // another's. The canonical pair no longer reaches any hop's bytes.
    let route_id = session::hop_route_id(&common.source_onion_secret, &built.route.route_id, 1);
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);

    let ephemeral_private =
        session::ephemeral_private(&common.source_onion_secret, 1, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("d62e2106258f0358c831fa87e492e20a3c558503b8a2fe69411efad057426a8d"),
        ephemeral_private
    );
    assert_eq!(
        hex32("3000e2a7a368c566c17d84f84cc482b6394f8ef88cae9b2a829812ce7c81907e"),
        x25519_public(&ephemeral_private)
    );

    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.hop_static_private[1]));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("dae41eef3c4771354d30f1a193c60dad8e4f4324c55f76cf90e14a3e57cc4e3c"),
        shared
    );

    let session_key = session::hop_session_key(&shared, 1, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("3b178aeaa056ca31e9ec9f29b67ebb68e1455d9987ea5e46ebee62e345852ace"),
        session_key
    );
    assert_eq!(
        hex("e3110cfde372f6fb51673898"),
        session::payload_nonce(&session_key, 1, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("5209f0265d4f7bf5c3e69c35"),
        session::instructions_nonce(&session_key, 1, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex32("a73fb7bfd4cfeae05da30efe82fed1470454d5c47339d81920c7b5f9ebe22e7b"),
        session::mac_key(&session_key, 1, &route_id, &message_id).unwrap()
    );
    // The RFC publishes hop 1's AADs too, and the suite asserted neither.
    // A defect in the AAD's purpose byte or in the hop-index encoding at an
    // odd index would otherwise pass the whole suite, which is exactly the
    // parity gap this vector was added in v1.4.5 to close.
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a61616400012836f990f5b3a7b7c03174a48b11f828dab45490b91795682efd11e496865bf6fcd867382bde1f7db434fb8424b9f85e983916456db3e405660a95c25850656700"),
        session::aad(1, &route_id, &message_id, session::PURPOSE_PAYLOAD)
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a61616400012836f990f5b3a7b7c03174a48b11f828dab45490b91795682efd11e496865bf6fcd867382bde1f7db434fb8424b9f85e983916456db3e405660a95c25850656701"),
        session::aad(1, &route_id, &message_id, session::PURPOSE_INSTRUCTIONS)
    );
}

// ---------------------------------------------------------------- Vector 3

#[test]
fn vector_3_the_destination_layers_key_material() {
    let common = common();
    let built = build(&common);
    // F19: a hop's key material is derived from its **own** per-hop
    // ids, so an observer holding one hop's `route_id` cannot recompute
    // another's. The canonical pair no longer reaches any hop's bytes.
    let route_id = session::hop_route_id(
        &common.source_onion_secret,
        &built.route.route_id,
        session::DESTINATION_HOP_INDEX,
    );
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);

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
        hex32("2422c7170512d810959c5e572168f55fd42aa8dd0c78f11547fffe984d60e9c2"),
        ephemeral_private
    );
    assert_eq!(
        hex32("33758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560f"),
        x25519_public(&ephemeral_private)
    );

    let dest_shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let secret = StaticSecret::from(ephemeral_private);
        let peer = PublicKey::from(x25519_public(&common.destination_static_private));
        secret.diffie_hellman(&peer).to_bytes()
    };
    assert_eq!(
        hex32("7c6d63b35fcf6b8634d60c62233ceb5ee9266f0e234bdf1cff778b909e8fe117"),
        dest_shared
    );

    let dest_key = session::destination_key(&dest_shared, &route_id, &message_id).unwrap();
    assert_eq!(
        hex32("48a28034cb24a603f77efb1e4a3aa103d602058bfc2132c2a42cbd29211cbcbf"),
        dest_key
    );
    assert_eq!(
        hex("2e467514f3da6f7c354d9d6f"),
        session::destination_nonce(&dest_key, &route_id, &message_id).unwrap()
    );
    assert_eq!(
        hex("6f63727970743a6f6e696f6e3a76323a616164ffffd1fdd28f2f1c4b32e83de994d80de5b0e678e23372fd5bc8a0698861a7480f084f8148eda9f5d8afc0227230e8a986c37a44c53f55098db1b2f17fbf7b23ac8302"),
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
    let expected = hex("ce0a66f379a0560dff1a33b64604d005cee03289daf16834801d2a2b7db0e51d270596c45ffd06f00252850ec2f358d6fa1be673e78cef933858ea927a5ac13cd6b903ccb77e80aa776172d67a45168bfded968b44be9b838b918c6eb3a5bd850106000376960fe680808bc585c4b8ab63f86d82d8ff64aa15164a5e478f5b37926a1b54000000000000000000000000000000000000000000000000000000000000000007c8f542e61aa6b4");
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
        hex32("ae39602f0c79c67fd165f0be25179ae1be602dc2ee1b7be84ac7d0d3d55d9c0a"),
        record0.hop_mac
    );
    assert_eq!(
        hex32("140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b"),
        record0.transport_vector_root
    );

    // F19: the whole envelope is 320 + 542 * 3 + 24 bytes. The per-hop
    // growth from 370 to 542 is the 172-byte outer header that each hop's
    // blob now carries for the hop below it.
    assert_eq!(1970, built.envelope.len());
}

// --------------------------------------------------------------- Vector 10

#[test]
fn vector_10_the_destination_descriptor_and_layer() {
    let common = common();
    let built = build(&common);
    // F19: the destination's descriptor carries its **own** per-hop ids and
    // its own per-hop root, not the canonical ones.
    let route_id = session::hop_route_id(
        &common.source_onion_secret,
        &built.route.route_id,
        session::DESTINATION_HOP_INDEX,
    );
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);
    let descriptor = DestinationDescriptor {
        route_id,
        message_id,
        dest_ephemeral_public: hex32(
            "33758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560f",
        ),
        layered_route_root: types::per_hop_root(
            &built.route.layered_route_root,
            session::DESTINATION_HOP_INDEX,
        ),
        payload_length: 24,
    };
    assert_eq!(
        hex("d1fdd28f2f1c4b32e83de994d80de5b0e678e23372fd5bc8a0698861a7480f084f8148eda9f5d8afc0227230e8a986c37a44c53f55098db1b2f17fbf7b23ac8333758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560fd094e3ed4e7feb0f4b1d87325b4a75f687298c391337184063cd514669b994940000001800112233445566778899aabbccddeeff0102030405060708"),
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
    // `MAX_PLAINTEXT = carrier_max_payload - DOT_OVERHEAD - ONION_OVERHEAD(H)`
    // with `ONION_OVERHEAD(H) = 320 + 542 * H` under F19, so the threshold is
    // `602 + 542 * H`: 1686 at H=2, 2228 at H=3, 4938 at H=8.
    //
    // These values were pinned at the pre-F19 `320 + 370 * H` while
    // `types::max_envelope_len` had already moved to 542. Route selection
    // therefore admitted carriers whose real envelope exceeds their ceiling —
    // Discord at three hops and Telegram at seven and eight.
    assert_eq!(314, route::max_plaintext(&[PlatformType::Discord], 2));
    assert_eq!(-228, route::max_plaintext(&[PlatformType::Discord], 3));
    assert_eq!(-2938, route::max_plaintext(&[PlatformType::Discord], 8));
    assert_eq!(2410, route::max_plaintext(&[PlatformType::Telegram], 2));
    assert_eq!(1868, route::max_plaintext(&[PlatformType::Telegram], 3));
    assert_eq!(-842, route::max_plaintext(&[PlatformType::Telegram], 8));
    assert_eq!(63850, route::max_plaintext(&[PlatformType::Matrix], 2));
    assert_eq!(63308, route::max_plaintext(&[PlatformType::Matrix], 3));
    assert_eq!(60598, route::max_plaintext(&[PlatformType::Matrix], 8));
    assert_eq!(38314, route::max_plaintext(&[PlatformType::Slack], 2));
    assert_eq!(37772, route::max_plaintext(&[PlatformType::Slack], 3));
    assert_eq!(35062, route::max_plaintext(&[PlatformType::Slack], 8));
    assert_eq!(63849, route::max_plaintext(&[PlatformType::Udp], 2));
    assert_eq!(63307, route::max_plaintext(&[PlatformType::Udp], 3));
    assert_eq!(60597, route::max_plaintext(&[PlatformType::Udp], 8));
}

/// The carrier-ceiling arithmetic and the pre-decryption size bound must agree
/// on the per-hop term.
///
/// Both describe the same envelope, so `max_envelope_len(H)` and
/// `onion_overhead(H) + MAX_PAYLOAD` are the same number by construction. They
/// were written out separately and drifted: F19 updated `max_envelope_len` to
/// a 542-byte per-hop term while `onion_overhead` kept the pre-F19 370, so
/// route selection admitted carriers whose real envelope exceeds their ceiling
/// — Discord at three hops, Telegram at seven and eight.
///
/// Both terms now derive from `types::ONION_PER_HOP_OVERHEAD`, and this test is
/// what keeps them from being written out separately again.
#[test]
fn the_ceiling_arithmetic_and_the_size_bound_agree() {
    for hop_count in MIN_HOP_COUNT..=MAX_HOP_COUNT {
        assert_eq!(
            types::max_envelope_len(hop_count),
            route::onion_overhead(hop_count) + MAX_PAYLOAD,
            "hop_count {hop_count}"
        );
    }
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

    // The forwarded envelope is the next hop's **own outer header**, then hop
    // 1's record, then hop 1's blob — and it is the bytes the source built.
    // F19: the relay emits its decrypted inner layer verbatim. That layer
    // already begins with the next hop's own outer header, so the 172 bytes
    // the relay used to prepend are now inside the layer it forwards.
    let forwarded = peeled.plaintext.clone();
    // The entry hop's blob is the largest: it carries every layer below it.
    assert!(forwarded.len() < built.envelope.len());
    // The 902 is the old 558 plus the two 172-byte outer headers that now
    // travel inside this hop's blob: hop 2's, and the destination's below it.
    // Before F19 those headers were not in the blob at all, because the relay
    // re-emitted its own header instead.
    assert_eq!(OUTER_HEADER_LEN + HOP_RECORD_LEN + 902, forwarded.len());
    // And the bytes it starts with are hop 1's header, not hop 0's.
    let hop1_header = OuterHeader::from_bytes(&forwarded).unwrap();
    assert_ne!(
        hop1_header.route_id,
        OuterHeader::from_bytes(&built.envelope).unwrap().route_id,
        "the next hop's header must be its own per-hop header"
    );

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

    // F19: the relay emits its decrypted inner layer verbatim. That layer
    // already begins with the next hop's own outer header.
    let forwarded = peeled.plaintext.clone();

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

    // The destination opens it. F19: the exit's plaintext is the
    // destination's **own outer header** followed by the still-sealed
    // destination layer, so the destination reads its per-hop
    // `(route_id, message_id)` and its ephemeral public from that header.
    //
    // This used to re-derive the destination key here from the **canonical**
    // `built.route.route_id` / `built.message_id`. Under F19 that pair no
    // longer reaches the destination layer, so the derivation asserted a
    // model the wire no longer has. `open_destination` is the single
    // implementation of the destination's steps, so the test calls it rather
    // than keeping a second, now-wrong copy of the derivation.
    let mut duplicates = session::DestinationDuplicateSet::new();
    let opened = onion::open_destination(
        &peeled.plaintext,
        &common.destination_static_private,
        &mut duplicates,
    )
    .expect("the destination opens its layer");
    assert_eq!(common.payload, opened.payload);
    // And the id it opened under is its own, not the canonical one.
    assert_ne!(
        opened.route_id, built.route.route_id,
        "the destination's route id must be per-hop"
    );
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
    envelope[96..98].copy_from_slice(&0x0107u16.to_be_bytes());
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
        Err(octo_network::orr::OrrError::UnsupportedProtocolVersion { version: 0x0107 })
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
    assert_eq!(hex("00000202020202020202020202020202020202020202020202020202020202020202140287a8396a4e33527cab2d641b0d008c3364958af90977159c97287425337b76960fe680808bc585c4b8ab63f86d82d8ff64aa15164a5e478f5b37926a1b544af57d87dd9855537630dd4cac99a347bf7ae844bdf950b3acb5bc516d422bfd37c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b000000000000000000000000000000000000000000000000000000000000000047bd4840533a8f00fee2ac1241c392fcf87a4387db83ecdb76573a7ef112a82a0a4f60986b471cd51638e179a116e48f2eea19d89f48ecfc180b06244562e6faf4e77cb178d950a50e2cd99dba11354d41745560fcad11246b25dad3a2918b3c4391948e9a089d8511f108d3527a9f7f00000000000000000000000000000000ae39602f0c79c67fd165f0be25179ae1be602dc2ee1b7be84ac7d0d3d55d9c0a"), record0.to_vec());
    let blob0 = &built.envelope[OUTER_HEADER_LEN + HOP_RECORD_LEN..];
    assert_eq!(hex("1c8f56e03e9c1e2631c6563f2f65ddba1b227a6935e6ae901120ca7f986570f9a993f616c7331f9fa905ef693f05b0c20b5defbb19c5957c4b543000dcb27c90e8cc4b9a8ec05ef49cfd583c062b2aeef352cacda899688be39c6c6dde266dd19e337defcf7e2786998033f999a759264825813f6bc769b6581ebe1e2bdf116d2330278c2b8609762f388956ba6291ece075216df7738eae2864799dee199892b1a5c39196a876de16ca450fc48e8091ad1fefc45c53e944dcd70f2108ec2c662ed96b1a2e592fe25f37888e79bdf087f736d8820b888d62f0abda80330db17d32dd296d51f1299edf1220de22309cd502272416400cb763b763ba6e4186ff089b3fbe46093402c07df53920fbb96782a3325adbda756dac614791a1ae748358a28be20fb2f3b24ec6424940d8553e1c8131a77994d616bb103e434ce0b32c873e10384983243cb0e5c69872fc8f9bf9115616df5f185505ef41584cfd964427e9f1f2186d3ed12edf0bda0eb0f4922d3cfbe951dc4821cb00943b6922ee480106c137051326197cfc6e6acffe772fd88b7370396c4852600dcfb639525e116358f8c4c9e6da58aaecae424be04ffb315597870a186afb6112d12da8941fa86e9f9d479d7a1c114bc70e4ad18fc578e1534fe2b8cc40f91014bac3f82fd50425e4cc3139cea24d1ad638a84f757c9049fb415a74913b8ab964ec5e87c26257646663212804fb575621e2cb1784d64c9383a19db2fc2b511789ab00c96cc6f60f96d0b9355511dc93a14408af4dafbd7a43306d3dbbbcc49df806c76613cdaf0ce7c205c3d43914ad03002e370b9b0791b5eab7b3b5c6088776bc47682f39acf889b47e0a2ebbe3b90d35af9133ab561446659cb5960eee11eb5b2894702fc38ebdc3f5d2f80fa7b6a3f938104b20bda807972dda78f6baee2d59e07a81bd3cccad81c6fda2aa6e1f75be375459b385a95be2c331ecb092e64de47e5001e182dca625f9b7555c894a6179e27cd29522556b81cb08dc246cdc350c4367af0f9daf96766a1e5a855d3d439e2422ca5297a9d7e666348a0d430f31aaca85323b7e06fdf06d3cf4a27640ad452126b79eb5faaf051d420b645dcaa2c01d01d88142b9d6c43e8e436608cc74b822d43da77b519c4ab32e1e25eedc2ed18a00dd8bd8dbf0d2f62ffa5a76a19f69c9342a3b783b6466c06a2bf12ff95393af3098eeff9fd10c46a5d20da314ed4d3c2f8868496cc4e380a2d2498e575385539b14a9e313d08a32abc3ea7bd18af9b90861c61415165d53e502ff3001a818ffbaa43daeec2c3b656882ea090872850491360ba0dc312cb4bcba35a787ac7b0765ff6c0e3e860cdd6823cf2c6d7ea8d0582e7e660b5718be14634577cab949200e2ffe23f544d401d9b0e57f13964a21d7cdd6d7085ab00771e2c4959c55a765d53ca611f8ee64e0b4fbb18bd3872693ee1237f9fff8ea84bc5628fb9a8212cb517d73ad91089e2ed2a70c72f9981f7f9cb10c4f2b9ca534018e2b855cb79c25ed00e4e6f03574101bf2f9462292f4a5edf2225b7ce9f5b24d9c87b67744fb297c5771689e4a404ca67537d3eaeee3bd46e79f5f76afb94b0938a491e2e8015080384e96e94fdd9c9fce427aa9a96fa571c8d97620badc400493ed0058db1dae3504356022bac5b5a5c3288d93b457a057b74f196204037b89ec8d87c51df4faff3550c0ade5c08f889960355b76b77a98dc6f65d0f153eee4d9ed836675f6ea5799b506be80c75d1e7934af6ed330a4b013afbea8fe573a550f26f6236897588aef0790329c133cee9d7f7262ceb2b7a39210e6375556e55f72663581114bfd6bfe0c9abc489a8aa3afe9d22b4a5cf9e5c442996838fbca5bc65da29766ea4cfebe9ff2e0532fd17452e63c9c234edba193d05fe709a216b582adb402d79e58fb56f7ff0833148be28e55baada58373d4896c1037fdca1b41cd00c116d13c5c67a21923495f95af00d0504ea6e21b183d4eaea9aa0ad0d3b97a3640b718fa7053429c7e7430c3b9fa"), blob0.to_vec());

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
    let expected = hex("2836f990f5b3a7b7c03174a48b11f828dab45490b91795682efd11e496865bf6fcd867382bde1f7db434fb8424b9f85e983916456db3e405660a95c258506567b2c6ed3bc6855eef6405848e770292956bb3389525457775d719f9a307b1ebcf010600033000e2a7a368c566c17d84f84cc482b6394f8ef88cae9b2a829812ce7c81907e0000000000000000000000000000000000000000000000000000000000000000dd5957a0317cd6db000103030303030303030303030303030303030303030303030303030303030303030d80efa730f03253af3523e7017b9809b7cc66204865e8c24dbeca7b41a2b4693000e2a7a368c566c17d84f84cc482b6394f8ef88cae9b2a829812ce7c81907e644639272fe8577088f65101bd591d0b141456b88bd214f66783b826c1865f4437c6e8489eaef607c085bea95f382093cef29f5bfb62d59a659d3c1e191fb32b0000000000000000000000000000000000000000000000000000000000000000a8b7943470122f00f302afd8f449d1e1fa2519bd3803f1b541ce9184dae711092851b13ea458276f7e63dde9cb124688ac14965ce3b5396a1c75b7ca1bb2abaea7f33c8180f64ea025d21dc615d20f86feb421917d63572b2f2f90a6ecafc8c92987ac7f112c681818fdb430dfbb32f8000000000000000000000000000000009ecefff97dd86e4f87df5f953b6066f5eace01fb030ec444cd4cb33b03b62e977442bcbaa231e83237ec7b057c2e7911101974ff7b8c9a3901d0ebd0db865c2b0a4d9456e71a7e2c634e714b79acb51fafbb020f538d05f674da395d3e412a637ab0dd353f0c082b995be01d9949097e7fced017b59fc316fa9fdaaade832efca51d474b0e7b8341a0da547ccaf2dca5235b079e54987f389791ae126ea370892d600fcffdd2ee773f1265a88ee9c0e0822f9b6fd70b5b60f6fb731b1bb511649c6ba281ae539d94b4b742c375988e36ff02c81c633a509eb0fd8162c739f557c7086259208d08bebedcb214fbd9c7a5a820038d9104555a8eead67af79b13887e764d80b72262900948cb89fa4def40ed92e379effef44f5a0bd5caea3f445e8bc3ad69e29d7ae17ad1476d8df95ca42c02597c487d5616de9e4deb1c76a3580b2cd3531fb4faeb663d4065cacd5760d73f853cb13c924d4ec28e51cbaf2a4dda259883fbf881ce18900a524a9afc69f37e30a83c95b20b6b75f96006b49bf5308a98204bc4e7b875004de0947adafb7e909c738bc9db7678d4d6f6a7024f73ffa5bd8a0a2065d79e9db960262965607458ad2891c406f46958e78ab5899e1c7c566fefe77789a5b67d2be876d9bffdbcd54a8ff35254053ff9dadbfac617bc38066c78d7a35c3a804cdee385e72e5d7d59e6ad725fdd1519dd612c3d3f13b26a211ac577d42bc24defeb7bbd39de92c4a3d8dc51098c7e92b9e724371d5cdce0d929727d9539de763ace8fe19b509834c5228d7a5db1fd16024376e711b9dc9a5d628e0bb615e1cd4d86a3f09f8518fd6879df0ccd6064b418186624989fd6688f087cb3bf6e9dfbcbb0b8886a6b8b58623b5c4182b257b38d69d524f3639803e739119d8b50135a5d9cdfff800860c32a5a70eddf4c156b49d69fa8892c469611db9e0aaa1c0bf1463905e7c2e94842ae20a1efa7fe3f1d7c8b0c4cb42c6e4695501a7f6e484295278902600620c27336cba56ea3282b692380b1101e9d3ce15cd726c597344607eec4c3cfeee1a5786859916054dc2b41e7e7451933491b0207d64a7aaad140d8bb81a97c8bd152c1d8d9558838ac7d5ac8d9e1a295fd01bb4798f7b6a1c16678223adb65fcf0af96fa827684b8019b2c8fda8a67eda52a3ee5bbbe101a99c6829ee4fb2f88c3abb06daa62e453e486ca9b87fc5a23c1192f11bc297d692983c1448c08d30b2d7ae65d04a9fba13996052d2b354bfe0e0095549e2cd64ee1e42980516f51788c54e740f887bc57a4845f2b6bc1cf31bcd85f0ce3ec9db1");
    assert_eq!(expected, peeled0.plaintext);

    // Peel the middle hop: its plaintext is the exit hop's record and blob.
    // F19: verbatim inner layer, which begins with the next hop's header.
    let forwarded = peeled0.plaintext.clone();
    let mut state = RelayReplayState::default();
    let peeled1 = onion::peel(
        &forwarded,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .expect("hop 1 opens its layer");
    let expected = hex("983298050bcdcc89308d18080cd69f8bb111b7123f986ea73ede693191c8926b04b83da9c3a2700cbd171998e4c9a86ed61cdc4284efee63d069544af8acbbd5e86e28f18808f31ef32177236ec1a2943aaa4fb343202a947520b4b80d117e7601060003711921897048647a7bf027e5180371c539af17c9dcf15aff96e16984f8711b7c0000000000000000000000000000000000000000000000000000000000000000002c86466168a111000204040404040404040404040404040404040404040404040404040404040404040f3255645fcfcfe2c8047294042837e8817eeb7895595cef449798fa73e5456b711921897048647a7bf027e5180371c539af17c9dcf15aff96e16984f8711b7c8abcc37c3ec4676a11c72145de33e3274a63ffb81f077e061e7fee20850c310cb3cfa7e2d74328960e13d5c539244f7d3612cd86fc881fbf1e2f533e2422829b000000000000000000000000000000000000000000000000000000000000000004d67d9306b7b04ae6dd5f62660db0cc983b9d2362c08501401ae1a8e3f1af9ec4f63d9f59fe8a51cb3a201c5031158ae947ffe3379ba1c78692723d4bacb8b84681950ed85626aad15284b8cf9f1280d4278ccae986bf414664a7a3236251a8d2466d05cd4e14fa5d286aab464ae5fe0000000000000000000000000000000006fcee9d1044b1047e645437ee92a3135e9f0141387c427a293f01bcf0c79259cd8a39c17e54098b0d854c275e99d72c48d2a61cfc032ad65f64f56d582ffff488704785ca4d0b53b4036435f9979684d96cf316149b75d1c0b84d6c66869e6bf2ea71316f08e0593940d060696381d361105a1962b5ab66d39cf924e4c001c4e761b17051b369e22deb220a0f476e3d1df9cc0bc8f3f84c13b8c710351c9c0b1ccf358877ca6e0b2504f3d295f379f62c4892d4a76f6a801321e6d5c56b3fa9d33050b3c5142f62b4059ed911ba757a08e3c9b6ecc902d9b19631e75199253230b30be4f37e2797d02a2d4d67dc24a603640fa9b52ec27321817e58be3d639c41f8dbc822e70e1c6fe462cfb686ba980ebf76eb906fb0824f980ff05d956c7b80cf80644b8878eb9f96729651da39a19ac088e32e4ae5ef7b970039b049a036d633c743cbae55073a6c41f2c53252ff6a8d9972b7b817ea0b0e2f74cd9915c719c1659e72f64fbeeb9ea46d5e995803dfb95990294caf346f271ad8abcee8b014553bfc4913fb13");
    assert_eq!(expected, peeled1.plaintext);

    // Peel the exit hop: its plaintext is the destination layer, still sealed.
    // F19: verbatim inner layer, which begins with the next hop's header.
    let forwarded = peeled1.plaintext.clone();
    let mut state = RelayReplayState::default();
    let peeled2 = onion::peel(
        &forwarded,
        &common.hop_static_private[2],
        &[repeated(0x04)],
        &mut state,
        None,
    )
    .expect("the exit opens its layer");
    assert_eq!(hex("d1fdd28f2f1c4b32e83de994d80de5b0e678e23372fd5bc8a0698861a7480f084f8148eda9f5d8afc0227230e8a986c37a44c53f55098db1b2f17fbf7b23ac83d094e3ed4e7feb0f4b1d87325b4a75f687298c391337184063cd514669b994940106000333758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560f00000000000000000000000000000000000000000000000000000000000000008aa74d5c4edb2b7a536bc6ac58a2d8e47bd52c511095cb705577399b9cad90d3e44156af50307e549cfb95ae2a3937c542dddeda29e5f5956f66eded90e13de9f0163415001c539e6e4a8ae63d9e7bb633573781706ebb71ba680e1db5db4efb3ecd625aaa169d8d2a81bbba1834fade60f07ebfa0b00f940f65defe5186774a60940b705f01e852a3792ab6711750bb9a2d13e6177e9dfaf1cc0af9559779e87214aedac3239b133bcb39f4f983a2aaaef28b92"), peeled2.plaintext);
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
    // F19: verbatim inner layer, which begins with the next hop's header.
    let forwarded = peeled0.plaintext.clone();
    let mut state = RelayReplayState::default();
    let peeled1 = onion::peel(
        &forwarded,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .unwrap();
    // F19: verbatim inner layer, which begins with the next hop's header.
    let forwarded = peeled1.plaintext.clone();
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
    // F19: the exit's peeled plaintext begins with the destination's outer
    // header, so the blob sits one header further in.
    let exit_blob = &peeled1.plaintext[OUTER_HEADER_LEN + HOP_RECORD_LEN..];
    assert_eq!(hex("cd8a39c17e54098b0d854c275e99d72c48d2a61cfc032ad65f64f56d582ffff488704785ca4d0b53b4036435f9979684d96cf316149b75d1c0b84d6c66869e6bf2ea71316f08e0593940d060696381d361105a1962b5ab66d39cf924e4c001c4e761b17051b369e22deb220a0f476e3d1df9cc0bc8f3f84c13b8c710351c9c0b1ccf358877ca6e0b2504f3d295f379f62c4892d4a76f6a801321e6d5c56b3fa9d33050b3c5142f62b4059ed911ba757a08e3c9b6ecc902d9b19631e75199253230b30be4f37e2797d02a2d4d67dc24a603640fa9b52ec27321817e58be3d639c41f8dbc822e70e1c6fe462cfb686ba980ebf76eb906fb0824f980ff05d956c7b80cf80644b8878eb9f96729651da39a19ac088e32e4ae5ef7b970039b049a036d633c743cbae55073a6c41f2c53252ff6a8d9972b7b817ea0b0e2f74cd9915c719c1659e72f64fbeeb9ea46d5e995803dfb95990294caf346f271ad8abcee8b014553bfc4913fb13"), exit_blob.to_vec());

    // The exit's instruction block: the ciphertext, its tag, and the sixteen
    // zero padding bytes.
    let record2 = HopRecord::from_bytes(&forwarded[OUTER_HEADER_LEN..]).unwrap();
    assert_eq!(hex("04d67d9306b7b04ae6dd5f62660db0cc983b9d2362c08501401ae1a8e3f1af9ec4f63d9f59fe8a51cb3a201c5031158ae947ffe3379ba1c78692723d4bacb8b84681950ed85626aad15284b8cf9f1280d4278ccae986bf414664a7a3236251a8d2466d05cd4e14fa5d286aab464ae5fe00000000000000000000000000000000"), record2.encrypted_next_hop.to_vec());
    assert_eq!(
        hex("04d67d9306b7b04ae6dd5f62660db0cc983b9d2362c08501401ae1a8e3f1af9ec4f63d9f59fe8a51cb3a201c5031158ae947ffe3379ba1c78692723d4bacb8b84681950ed85626aad15284b8cf9f1280d4278ccae986bf414664a7a3236251a8d2466d05cd4e14fa5d286aab464ae5fe"),
        record2.encrypted_next_hop[..112].to_vec()
    );
    assert_eq!(
        hex32("06fcee9d1044b1047e645437ee92a3135e9f0141387c427a293f01bcf0c79259"),
        record2.hop_mac
    );
}

/// Vector 10's destination descriptor, byte for byte.
#[test]
fn vector_10_the_destination_descriptor_is_byte_exact() {
    let common = common();
    let built = build(&common);
    // F19: the destination's descriptor carries its **own** per-hop ids and
    // its own per-hop root, not the canonical ones.
    let route_id = session::hop_route_id(
        &common.source_onion_secret,
        &built.route.route_id,
        session::DESTINATION_HOP_INDEX,
    );
    let message_id = session::message_id(&common.source_onion_secret, &route_id, 0);
    let descriptor = DestinationDescriptor {
        route_id,
        message_id,
        dest_ephemeral_public: hex32(
            "33758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560f",
        ),
        layered_route_root: types::per_hop_root(
            &built.route.layered_route_root,
            session::DESTINATION_HOP_INDEX,
        ),
        payload_length: 24,
    };
    assert_eq!(
        hex("d1fdd28f2f1c4b32e83de994d80de5b0e678e23372fd5bc8a0698861a7480f084f8148eda9f5d8afc0227230e8a986c37a44c53f55098db1b2f17fbf7b23ac8333758a68298259548f8f61177794344d222e08b8fadec488232485201f6a560fd094e3ed4e7feb0f4b1d87325b4a75f687298c391337184063cd514669b994940000001800112233445566778899aabbccddeeff0102030405060708"),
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
    envelope[96..98].copy_from_slice(&0x0107u16.to_be_bytes());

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
            Err(octo_network::orr::OrrError::UnsupportedProtocolVersion { version: 0x0107 })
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

    // Each relay receives its own `outer_header || record[i] || blob[i]` and
    // opens its own layer. F19: it forwards its decrypted inner layer
    // **verbatim**, and that layer already begins with the next hop's own
    // outer header, so the exit hands on `dest_header || destination_layer`.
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
        // F19: the relay emits its decrypted inner layer verbatim, and that
        // layer already begins with the next hop's own outer header.
        forwarded.clear();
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
    // F19: the destination reads the route id from **its own** header, which
    // is the destination's per-hop id — not the canonical `built.route.route_id`.
    let dest_header = OuterHeader::from_bytes(&current).unwrap();
    assert_eq!(opened.route_id, dest_header.route_id);
    assert_ne!(
        opened.route_id, built.route.route_id,
        "the destination's route id must be per-hop, or an entry+exit adversary \
         can still join the two observations"
    );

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
/// exit hands to the destination: the destination's own outer header
/// followed by the still-sealed destination layer (F19).
fn forward_to_destination(common: &Common, built: &onion::ConstructedOnion) -> Vec<u8> {
    let hops = hops(common);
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
        // F19: verbatim inner layer, which begins with the next hop's header.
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
    // The pair is already known: a re-delivery. F19: it is the **destination's
    // own** per-hop pair, which is what its header carries.
    let dest_header = OuterHeader::from_bytes(&forwarded).unwrap();
    duplicates.insert(dest_header.route_id, dest_header.message_id);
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
    // §2.7.7 with F19 applied: the maximum envelope is
    // `320 + 542 x hop_count + payload`, where 542 is the 370-byte per-hop
    // term (354-byte record + 16-byte blob tag) plus the 172-byte outer header
    // the hop's inner layer now carries for the next hop. The maximum payload
    // is 65536 bytes.
    assert_eq!(types::max_envelope_len(8), 70_192);
    assert_eq!(types::max_envelope_len(3), 320 + 542 * 3 + 65_536);
    assert_eq!(types::max_envelope_len(1), 320 + 542 + 65_536);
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
    // `282 + (320 + 542 x H)`, so Discord is admissible at two hops (1686)
    // and excluded from three hops (2228).
    //
    // Under the pre-F19 `370` term the boundary sat at four hops, which let
    // route selection pick Discord for a three-hop route whose real envelope
    // is 2228 bytes against a 2000-byte ceiling.
    assert!(!route::is_excluded_at(PlatformType::Discord, 2));
    assert!(route::is_excluded_at(PlatformType::Discord, 3));
    // Telegram's ceiling is 4096: admissible at six hops (3854), excluded at
    // seven (4396). The pre-F19 term admitted it at every permitted hop count.
    assert!(!route::is_excluded_at(PlatformType::Telegram, 6));
    assert!(route::is_excluded_at(PlatformType::Telegram, 7));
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

/// Vector 4's **legacy** negative control, which the RFC publishes as
/// "executable" and which no test exercised.
///
/// The legacy construction (v1.1.0) sealed both of the exit hop's plaintexts
/// under one nonce with empty AAD, so the XOR of the two ciphertexts equals
/// the XOR of the two plaintexts — a leak to any party holding both, and the
/// relay holds both. The corrected construction separates the nonces and
/// binds each AAD, so the two XORs differ.
///
/// F19: the exit's payload plaintext is now the destination's own outer
/// header followed by the sealed destination layer, so the legacy payload
/// ciphertext is 360 bytes, not the 188 it was before the per-hop header
/// travelled inside the layer.
#[test]
fn vector_4_the_legacy_construction_leaks_the_plaintext_xor() {
    let common = common();
    let built = build(&common);
    let secret = &common.source_onion_secret;
    let hop = 2u16;
    let route_id = session::hop_route_id(secret, &built.route.route_id, hop);
    let message_id = session::message_id(secret, &route_id, 0);

    let ephemeral_private =
        session::ephemeral_private(secret, hop, &route_id, &message_id).unwrap();
    let shared = {
        use x25519_dalek::{PublicKey, StaticSecret};
        let s = StaticSecret::from(ephemeral_private);
        let p = PublicKey::from(x25519_public(&common.hop_static_private[2]));
        s.diffie_hellman(&p).to_bytes()
    };
    let session_key = session::hop_session_key(&shared, hop, &route_id, &message_id).unwrap();

    // Peel to the exit, whose plaintext is the destination's header plus the
    // still-sealed destination layer — the legacy payload plaintext.
    let mut state = RelayReplayState::default();
    let p0 = onion::peel(
        &built.envelope,
        &common.hop_static_private[0],
        &[repeated(0x02)],
        &mut state,
        None,
    )
    .unwrap();
    let mut state = RelayReplayState::default();
    let p1 = onion::peel(
        &p0.plaintext,
        &common.hop_static_private[1],
        &[repeated(0x03)],
        &mut state,
        None,
    )
    .unwrap();
    let mut state = RelayReplayState::default();
    let p2 = onion::peel(
        &p1.plaintext,
        &common.hop_static_private[2],
        &[repeated(0x04)],
        &mut state,
        None,
    )
    .unwrap();
    let payload_plaintext: &[u8] = &p2.plaintext;
    assert_eq!(344, payload_plaintext.len());

    let instructions = hex("05050505050505050505050505050505050505050505050505050505050505050003d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3d3000602020000000000000000000000000000000000000000000000000000");

    // The published legacy nonce, and the two published legacy ciphertexts.
    let mut info = b"ocrypt:nonce:v1".to_vec();
    info.extend_from_slice(&hop.to_be_bytes());
    let mut legacy_nonce = [0u8; 12];
    session::derive(b"ocrypt:nonce:v1", &session_key, &info, &mut legacy_nonce).unwrap();
    assert_eq!(hex("cd30c41537da5fba4a9cc526"), legacy_nonce.to_vec());

    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&session_key));

    let legacy_ct_payload = cipher
        .encrypt(Nonce::from_slice(&legacy_nonce), payload_plaintext)
        .unwrap();
    let legacy_ct_instructions = cipher
        .encrypt(Nonce::from_slice(&legacy_nonce), instructions.as_slice())
        .unwrap();
    assert_eq!(360, legacy_ct_payload.len());
    assert_eq!(112, legacy_ct_instructions.len());

    let xor = |a: &[u8], b: &[u8]| -> Vec<u8> {
        a[..24].iter().zip(&b[..24]).map(|(x, y)| x ^ y).collect()
    };

    // The defect: the ciphertext XOR equals the plaintext XOR.
    assert_eq!(
        xor(&legacy_ct_payload, &legacy_ct_instructions),
        xor(payload_plaintext, &instructions),
        "the legacy construction leaks the XOR of the two plaintexts"
    );
    // And it is published, so a reader can check the equality themselves.
    assert_eq!(
        hex("d4f8d78a2a194e37ed38ec91dd08e0b5e37de73677f85ecd"),
        xor(&legacy_ct_payload, &legacy_ct_instructions)
    );

    // The corrected construction does not leak: its ciphertext XOR differs.
    let corrected_payload = hex("cd8a39c17e54098b0d854c275e99d72c48d2a61cfc032ad65f64f56d582ffff488704785ca4d0b53b4036435f9979684d96cf316149b75d1c0b84d6c66869e6bf2ea71316f08e0593940d060696381d361105a1962b5ab66d39cf924e4c001c4e761b17051b369e22deb220a0f476e3d1df9cc0bc8f3f84c13b8c710351c9c0b1ccf358877ca6e0b2504f3d295f379f62c4892d4a76f6a801321e6d5c56b3fa9d33050b3c5142f62b4059ed911ba757a08e3c9b6ecc902d9b19631e75199253230b30be4f37e2797d02a2d4d67dc24a603640fa9b52ec27321817e58be3d639c41f8dbc822e70e1c6fe462cfb686ba980ebf76eb906fb0824f980ff05d956c7b80cf80644b8878eb9f96729651da39a19ac088e32e4ae5ef7b970039b049a036d633c743cbae55073a6c41f2c53252ff6a8d9972b7b817ea0b0e2f74cd9915c719c1659e72f64fbeeb9ea46d5e995803dfb95990294caf346f271ad8abcee8b014553bfc4913fb13");
    let corrected_instructions = hex("04d67d9306b7b04ae6dd5f62660db0cc983b9d2362c08501401ae1a8e3f1af9ec4f63d9f59fe8a51cb3a201c5031158ae947ffe3379ba1c78692723d4bacb8b84681950ed85626aad15284b8cf9f1280d4278ccae986bf414664a7a3236251a8d2466d05cd4e14fa5d286aab464ae5fe");
    assert_ne!(
        xor(&corrected_payload, &corrected_instructions),
        xor(payload_plaintext, &instructions),
        "the corrected construction must not leak the plaintext XOR"
    );

    // The rejection assertions the vector is titled for.
    let nonce_payload = session::payload_nonce(&session_key, hop, &route_id, &message_id).unwrap();
    let nonce_instructions =
        session::instructions_nonce(&session_key, hop, &route_id, &message_id).unwrap();
    let aad_payload = session::aad(hop, &route_id, &message_id, session::PURPOSE_PAYLOAD);
    let aad_instructions = session::aad(hop, &route_id, &message_id, session::PURPOSE_INSTRUCTIONS);

    // The legacy ciphertext does not open under the current nonce and AAD.
    assert!(cipher
        .decrypt(
            Nonce::from_slice(&nonce_payload),
            Payload {
                msg: &legacy_ct_payload,
                aad: &aad_payload,
            },
        )
        .is_err());
    // The corrected construction opens under its own nonce and AAD.
    assert!(cipher
        .decrypt(
            Nonce::from_slice(&nonce_payload),
            Payload {
                msg: &corrected_payload,
                aad: &aad_payload,
            },
        )
        .is_ok());
    // Swapping the nonces across purposes fails.
    assert!(cipher
        .decrypt(
            Nonce::from_slice(&nonce_instructions),
            Payload {
                msg: &corrected_payload,
                aad: &aad_payload,
            },
        )
        .is_err());
    // And the legacy nonce is not the current payload nonce.
    assert_ne!(legacy_nonce.to_vec(), nonce_payload.to_vec());
    // Swapping the **AADs** across purposes fails as well. This assertion is
    // what gates the purpose byte in `session::aad`: the nonce-swap assertion
    // above covers the nonce's purpose binding, and without this one nothing
    // in this vector exercises the AAD's, so an `aad` that ignored its purpose
    // argument would pass every other assertion here.
    assert!(cipher
        .decrypt(
            Nonce::from_slice(&nonce_payload),
            Payload {
                msg: &corrected_payload,
                aad: &aad_instructions,
            },
        )
        .is_err());
}
